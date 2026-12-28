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

    export struct ChooserText {
        heading: string,
        play: string,
        usb: string,
        refresh: string,
        automatic: string,
        connect: string,
        trace: string,
        logs: string,
        privacy: string,
        open-web: string,
        searching: string,
    }

    export component Chooser inherits Window {
        title: "FemtoChess";
        preferred-width: 470px;
        in property <ChooserText> labels;
        in property <bool> searching;
        in property <[string]> addresses;
        in property <string> web-status;
        callback search-web();
        callback open-web(int);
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
            Text { text: root.labels.heading; font-size: 22px; font-weight: 600; }
            Button {
                text: root.labels.play;
                primary: true;
                clicked => { root.play(-1, 0, 0); }
            }
            HorizontalBox {
                if root.addresses.length > 0: ComboBox {
                    model: root.addresses;
                    current-index <=> root.selected;
                    horizontal-stretch: 1;
                }
                Button {
                    text: root.searching ? root.labels.searching : root.labels.open-web;
                    enabled: !root.searching;
                    clicked => {
                        if root.addresses.length > 0 {
                            root.open-web(root.selected);
                        } else {
                            root.search-web();
                        }
                    }
                }
            }
            if root.web-status != "": HorizontalBox {
                Text { text: root.web-status; wrap: word-wrap; horizontal-stretch: 1; }
                if root.addresses.length > 0: Button {
                    text: root.labels.refresh;
                    clicked => { root.search-web(); }
                }
            }
            Text { text: root.labels.usb; wrap: word-wrap; }
            HorizontalBox {
                ports := ComboBox {
                    model: root.devices;
                    enabled: root.devices.length > 0;
                    horizontal-stretch: 1;
                }
                Button { text: root.labels.refresh; clicked => { root.refresh(); ports.current-index = 0; } }
            }
            HorizontalBox {
                protocol := ComboBox {
                    model: [root.labels.automatic, "USB e-board", "Certabo", "Millennium ChessLink", "Saitek OSA"];
                    enabled: root.devices.length > 0 && !ports.current-value.starts-with("Chessnut");
                    horizontal-stretch: 1;
                }
                if protocol.enabled && protocol.current-index == 4: ComboBox {
                    model: root.osa-rates;
                    current-index <=> root.rate-index;
                }
            }
            Button {
                text: root.labels.connect;
                enabled: root.devices.length > 0 && ports.current-index >= 0;
                clicked => { root.play(ports.current-index, protocol.current-index, root.rate-index); }
            }
            HorizontalBox {
                CheckBox {
                    text: root.labels.trace;
                    checked <=> root.trace-board;
                }
                Button {
                    text: root.labels.logs;
                    clicked => { root.open-logs(); }
                }
            }
            Text {
                text: root.labels.privacy;
                wrap: word-wrap;
            }
            Text { text: root.message; wrap: word-wrap; min-height: 36px; }
        }
        private property <int> selected: 0;
        changed addresses => { selected = 0; }
    }
}
