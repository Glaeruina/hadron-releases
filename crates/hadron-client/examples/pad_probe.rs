//! La sonde des manettes : pendant 30 secondes, écrit chaque bouton qui change, vu de trois
//! façons (gilrs ; `Windows.Gaming.Input.Gamepad`, palettes comprises ; `RawGameController`,
//! tous les boutons bruts de l'appareil). Sert à savoir où arrivent les boutons en plus d'une
//! manette (palettes arrière, boutons près des gâchettes).
//!
//! `cargo run -p hadron-client --example pad_probe`

fn main() {
    let mut gilrs = gilrs::Gilrs::new().expect("gilrs");
    for (_, pad) in gilrs.gamepads() {
        println!(
            "gilrs : {} ({:04X}:{:04X})",
            pad.name(),
            pad.vendor_id().unwrap_or(0),
            pad.product_id().unwrap_or(0)
        );
    }
    #[cfg(windows)]
    let mut wgi = wgi::Probe::default();
    let start = std::time::Instant::now();
    println!("Appuie sur chaque bouton (les palettes, les boutons près des gâchettes)… 30 s");
    while start.elapsed().as_secs() < 30 {
        while let Some(event) = gilrs.next_event() {
            match event.event {
                gilrs::EventType::ButtonPressed(b, code) => {
                    println!("gilrs : {b:?} enfoncé (code {code})")
                }
                gilrs::EventType::ButtonReleased(b, code) => {
                    println!("gilrs : {b:?} relâché (code {code})")
                }
                _ => {}
            }
        }
        #[cfg(windows)]
        wgi.tour();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(windows)]
mod wgi {
    use windows::Gaming::Input::{GameControllerSwitchPosition, Gamepad, RawGameController};

    #[derive(Default)]
    pub struct Probe {
        buttons: Vec<u32>,
        raw: Vec<Vec<bool>>,
        told: bool,
    }

    impl Probe {
        pub fn tour(&mut self) {
            let Ok(pads) = Gamepad::Gamepads() else {
                return;
            };
            let n = pads.Size().unwrap_or(0);
            self.buttons.resize(n as usize, 0);
            for i in 0..n {
                let Ok(reading) = pads.GetAt(i).and_then(|p| p.GetCurrentReading()) else {
                    continue;
                };
                let now = reading.Buttons.0;
                let changed = now ^ self.buttons[i as usize];
                if changed != 0 {
                    println!(
                        "WGI Gamepad {i} : boutons {now:#07X} (changés {changed:#07X}{})",
                        if changed & 0x3C000 != 0 {
                            ", PALETTE"
                        } else {
                            ""
                        }
                    );
                }
                self.buttons[i as usize] = now;
            }
            let Ok(raws) = RawGameController::RawGameControllers() else {
                return;
            };
            let n = raws.Size().unwrap_or(0);
            self.raw.resize(n as usize, Vec::new());
            for i in 0..n {
                let Ok(raw) = raws.GetAt(i) else { continue };
                let count = raw.ButtonCount().unwrap_or(0) as usize;
                if !self.told {
                    println!(
                        "WGI brut {i} : {} ({:04X}:{:04X}), {count} boutons, {} axes, {} interrupteurs",
                        raw.DisplayName().map(|s| s.to_string()).unwrap_or_default(),
                        raw.HardwareVendorId().unwrap_or(0),
                        raw.HardwareProductId().unwrap_or(0),
                        raw.AxisCount().unwrap_or(0),
                        raw.SwitchCount().unwrap_or(0),
                    );
                }
                let mut buttons = vec![false; count];
                let mut switches = vec![
                    GameControllerSwitchPosition::default();
                    raw.SwitchCount().unwrap_or(0) as usize
                ];
                let mut axes = vec![0.0; raw.AxisCount().unwrap_or(0) as usize];
                if raw
                    .GetCurrentReading(&mut buttons, &mut switches, &mut axes)
                    .is_err()
                {
                    continue;
                }
                let old = &mut self.raw[i as usize];
                if old.len() == buttons.len() {
                    for (k, (a, b)) in old.iter().zip(&buttons).enumerate() {
                        if a != b {
                            println!(
                                "WGI brut {i} : bouton n° {k} {}",
                                if *b { "enfoncé" } else { "relâché" }
                            );
                        }
                    }
                }
                *old = buttons;
            }
            if n > 0 {
                self.told = true;
            }
        }
    }
}
