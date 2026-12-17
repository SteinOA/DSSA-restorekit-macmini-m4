//! Installs, checks and removes the temporary WinUSB package for one Mac mini M4
//! restore. Takes one fixed word and nothing else, and never touches Apple's
//! drivers or another package. `install` and `remove` must run as administrator.
//!
//! Exit codes: 0 done or ready, 1 failed or incomplete, 2 not administrator,
//! 3 nothing installed, 64 wrong use.

mod journal;
mod lifecycle;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() {
    use lifecycle::Status;
    use std::io::IsTerminal;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let [action] = args.as_slice() else {
        eprintln!("Bruk: dssa-driver-helper install|verify|remove");
        std::process::exit(64);
    };
    if !["install", "verify", "remove"].contains(&action.as_str()) {
        eprintln!("Bruk: dssa-driver-helper install|verify|remove");
        std::process::exit(64);
    }
    if action != "verify" && !windows::is_admin() {
        eprintln!("Dette trinnet må kjøres som administrator.");
        std::process::exit(2);
    }
    let mut system = match windows::Windows::new() {
        Ok(system) => system,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    let result = match action.as_str() {
        "install" => {
            println!("Legger til driver og midlertidig tillit. Mac-en røres ikke.");
            lifecycle::install(&mut system).map(|()| 0)
        }
        "remove" => {
            println!("Fjerner programmets driver og tillit. Apples drivere røres ikke.");
            lifecycle::remove(&mut system).map(|()| 0)
        }
        _ => lifecycle::verify(&system).map(|status| match status {
            Status::Ready => {
                println!("Driver og midlertidig tillit er på plass.");
                0
            }
            Status::NothingInstalled => {
                println!("Programmets driver og tillit er ikke på denne PC-en.");
                3
            }
            Status::Incomplete(problems) => {
                println!("Noe ligger igjen eller mangler. Kjør oppryddingen.");
                for problem in problems {
                    println!("- {problem}");
                }
                1
            }
        }),
    };
    let code = match result {
        Ok(code) => code,
        Err(error) => {
            println!("Feil: {error}");
            // An elevated window closes when the program ends.
            if std::io::stdin().is_terminal() {
                println!("Trykk Enter for å lukke.");
                let _ = std::io::stdin().read_line(&mut String::new());
            }
            1
        }
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Dette programmet virker bare på Windows.");
    std::process::exit(64);
}
