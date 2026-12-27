//! Connection requests go through the device's ordinary controls and host effects.
use femtochess_ui_model::{
    Computer, ComputerEvent, ComputerPairing, ComputerRequest, ConnectionChange, HostEffect,
    HostEvent, Language, NetworkNews, View, WebNews, samples::Table,
};

fn confirm(table: &mut Table) -> Vec<HostEffect> {
    let View::Wifi(page) = table.view() else {
        panic!("a confirmation")
    };
    table.tell(HostEvent::Command(page.actions[1].command))
}

#[test]
fn only_the_paired_computer_is_selected_and_it_can_be_forgotten() {
    let mut device = Table::sample("web", Language::En).expect("the Web screen");
    let computer = Computer {
        id: "c1".into(),
        name: "Study".into(),
        engine: "Gaia".into(),
        host: "localhost".into(),
        port: 8648,
        pairing: ComputerPairing::Paired,
    };
    let found = |list| HostEvent::Network(NetworkNews::Computers(ComputerEvent::Found(list)));
    let ask = |change| HostEvent::Web(WebNews::Confirm(change));
    let choose = ConnectionChange::UseComputer {
        id: computer.id.clone(),
        name: computer.name.clone(),
    };
    device.tell(found(vec![computer.clone()]));
    device.tell(ask(choose.clone()));
    let View::Wifi(page) = device.view() else {
        panic!("confirmation")
    };
    let accept = page.actions[1].command;
    device.tell(found(vec![]));
    device.tell(HostEvent::Command(accept));
    assert!(device.ui.preferences().computer.is_none());

    device.tell(found(vec![computer.clone()]));
    device.tell(ask(choose.clone()));
    device.tell(HostEvent::Web(WebNews::Closed));
    device.tell(HostEvent::Command(accept));
    assert!(device.ui.preferences().computer.is_none());

    device.tell(ask(choose));
    confirm(&mut device);
    assert_eq!(
        device.ui.preferences().computer.as_ref().map(|(id, _)| id),
        Some(&computer.id)
    );
    device.tell(ask(ConnectionChange::ForgetComputer {
        id: computer.id.clone(),
        name: computer.name,
    }));
    let effects = confirm(&mut device);
    assert!(device.ui.preferences().computer.is_none());
    assert!(effects.iter().any(
        |e| matches!(e, HostEffect::Computers(ComputerRequest::Forget(id)) if *id == computer.id)
    ));
}
