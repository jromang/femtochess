//! The PC's Bluetooth as the board's: a BLE peripheral through BlueZ, with one UART-like
//! service (the Pegasus emulation). BlueZ runs on its own thread with a small async runtime;
//! the rest of the simulator sees plain channels.

use std::str::FromStr;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use bluer::adv::{Advertisement, Type};
use bluer::gatt::local::{
    Application, Characteristic, CharacteristicControlEvent, CharacteristicNotify,
    CharacteristicNotifyMethod, CharacteristicWrite, CharacteristicWriteMethod, Service,
    characteristic_control,
};
use bluer::{Uuid, gatt::CharacteristicWriter};
use femtochess_eboard_proto::pegasus;
use femtochess_platform::{BleEvent, BleUart};
use futures::{FutureExt, StreamExt};
use tokio::sync::mpsc as async_mpsc;

/// Why no phone finds the board.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BleError {
    #[error(transparent)]
    Bluez(#[from] bluer::Error),
    #[error("a UUID of the Pegasus: {0}")]
    Uuid(#[source] <Uuid as FromStr>::Err),
    #[error("no thread for BlueZ: {0}")]
    Thread(#[from] std::io::Error),
    #[error("BlueZ did not answer")]
    Silent,
}

/// The UUIDs of the service and its two characteristics.
#[derive(Clone, Copy, Debug)]
struct UartUuids {
    service: Uuid,
    /// Written by the central.
    rx: Uuid,
    /// Notified by us.
    tx: Uuid,
}

impl UartUuids {
    fn pegasus() -> Result<UartUuids, <Uuid as FromStr>::Err> {
        Ok(UartUuids {
            service: pegasus::SERVICE_UUID.parse()?,
            rx: pegasus::RX_UUID.parse()?,
            tx: pegasus::TX_UUID.parse()?,
        })
    }
}

/// A BLE peripheral on the PC's default adapter.
#[derive(Debug)]
pub(crate) struct BluezUart {
    events: Receiver<BleEvent>,
    outgoing: async_mpsc::UnboundedSender<Vec<u8>>,
}

impl BluezUart {
    /// Powers the adapter, registers the Pegasus's service and advertises it under `name`.
    pub(crate) fn start(name: &str) -> Result<BluezUart, BleError> {
        let uuids = UartUuids::pegasus().map_err(BleError::Uuid)?;
        let (events_tx, events) = mpsc::channel();
        let (outgoing, outgoing_rx) = async_mpsc::unbounded_channel();
        // Whether it advertises, for the wait below alone.
        let (ready_tx, ready_rx) = mpsc::channel();
        let name = name.to_string();
        thread::Builder::new().name("ble".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(e) => {
                    // Whoever waits no more was told that BlueZ did not answer.
                    let _ = ready_tx.send(Err(BleError::Thread(e)));
                    return;
                }
            };
            runtime.block_on(async move {
                if let Err(e) = serve(name, uuids, events_tx, outgoing_rx, &ready_tx).await
                    && let Err(mpsc::SendError(Err(e))) = ready_tx.send(Err(e.into()))
                {
                    eprintln!("Bluetooth: {e}");
                }
            });
        })?;
        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(BluezUart { events, outgoing }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(BleError::Silent),
        }
    }
}

impl BleUart for BluezUart {
    fn poll(&mut self) -> Option<BleEvent> {
        self.events.try_recv().ok()
    }

    fn notify(&mut self, data: &[u8]) {
        // Its thread ended: the phone is gone too.
        let _ = self.outgoing.send(data.to_vec());
    }
}

async fn serve(
    name: String,
    uuids: UartUuids,
    events: mpsc::Sender<BleEvent>,
    mut outgoing: async_mpsc::UnboundedReceiver<Vec<u8>>,
    ready: &mpsc::Sender<Result<(), BleError>>,
) -> bluer::Result<()> {
    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    adapter.set_powered(true).await?;

    let writes = events.clone();
    let (mut notify_control, notify_handle) = characteristic_control();
    let app = Application {
        services: vec![Service {
            uuid: uuids.service,
            primary: true,
            characteristics: vec![
                Characteristic {
                    uuid: uuids.rx,
                    write: Some(CharacteristicWrite {
                        write: true,
                        write_without_response: true,
                        method: CharacteristicWriteMethod::Fun(Box::new(move |value, _request| {
                            let writes = writes.clone();
                            async move {
                                let _ = writes.send(BleEvent::Received(value));
                                Ok(())
                            }
                            .boxed()
                        })),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Characteristic {
                    uuid: uuids.tx,
                    notify: Some(CharacteristicNotify {
                        notify: true,
                        method: CharacteristicNotifyMethod::Io,
                        ..Default::default()
                    }),
                    control_handle: notify_handle,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let _app = adapter.serve_gatt_application(app).await?;
    let _advertising = adapter
        .advertise(Advertisement {
            advertisement_type: Type::Peripheral,
            service_uuids: [uuids.service].into_iter().collect(),
            local_name: Some(name),
            discoverable: Some(true),
            ..Default::default()
        })
        .await?;
    let _ = ready.send(Ok(()));

    let mut writer: Option<CharacteristicWriter> = None;
    let mut check = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            event = notify_control.next() => match event {
                Some(CharacteristicControlEvent::Notify(w)) => {
                    writer = Some(w);
                    let _ = events.send(BleEvent::Connected);
                }
                Some(_) => {}
                None => break,
            },
            data = outgoing.recv() => {
                let Some(data) = data else { break };
                if let Some(w) = writer.as_ref() {
                    // Longer messages go out in pieces; the app reads the length in the header.
                    let size = w.mtu().saturating_sub(3).max(20);
                    for chunk in data.chunks(size) {
                        if w.send(chunk).await.is_err() {
                            break;
                        }
                    }
                }
            }
            _ = check.tick() => {
                if writer.as_ref().is_some_and(|w| w.is_closed().unwrap_or(true)) {
                    writer = None;
                    let _ = events.send(BleEvent::Disconnected);
                }
            }
        }
    }
    Ok(())
}
