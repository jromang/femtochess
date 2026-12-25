//! The desktop simulator's board picker. Only the Slint-generated code needs unsafe.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::restriction,
    missing_debug_implementations,
    unreachable_pub,
    unsafe_code,
    reason = "Slint writes this code"
)]

slint::slint! {
    #[edition = "1.19"]
    import { Button, CheckBox, ComboBox, VerticalBox, HorizontalBox } from "std-widgets.slint";

    export component Chooser inherits Window {
        title: "FemtoChess";
        preferred-width: 470px;
        in property <[string]> devices;
        in property <string> message;
        in property <[string]> osa-rates;
        private property <int> rate-index: 0;
        in-out property <bool> trace-board;
        callback open-logs();
        callback refresh();
        callback play(int, int, int);
        VerticalBox {
            padding: 24px;
            spacing: 12px;
            Text { text: "Choose your chessboard"; font-size: 22px; font-weight: 600; }
            Button {
                text: "Play on the virtual board";
                primary: true;
                clicked => { root.play(-1, 0, 0); }
            }
            Text { text: "Or plug in a USB chessboard and select its port."; wrap: word-wrap; }
            HorizontalBox {
                ports := ComboBox {
                    model: root.devices;
                    enabled: root.devices.length > 0;
                    horizontal-stretch: 1;
                }
                Button { text: "Refresh"; clicked => { root.refresh(); ports.current-index = 0; } }
            }
            HorizontalBox {
                protocol := ComboBox {
                    model: ["Automatic", "USB e-board", "Certabo", "Millennium ChessLink", "Saitek OSA"];
                    enabled: root.devices.length > 0 && !ports.current-value.starts-with("Chessnut");
                    horizontal-stretch: 1;
                }
                if protocol.enabled && protocol.current-index == 4: ComboBox {
                    model: root.osa-rates;
                    current-index <=> root.rate-index;
                }
            }
            Button {
                text: "Connect USB board";
                enabled: root.devices.length > 0 && ports.current-index >= 0;
                clicked => { root.play(ports.current-index, protocol.current-index, root.rate-index); }
            }
            HorizontalBox {
                CheckBox {
                    text: "Log USB traffic";
                    checked <=> root.trace-board;
                }
                Button {
                    text: "Open logs folder";
                    clicked => { root.open-logs(); }
                }
            }
            Text {
                text: "USB logging records board data, including moves.";
                wrap: word-wrap;
            }
            Text { text: root.message; wrap: word-wrap; min-height: 36px; }
        }
    }
}
