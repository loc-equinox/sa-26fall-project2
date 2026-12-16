use std::{env, fs, path::PathBuf, process::ExitCode};

use deadlock_analysis::{analysis::analyze, cfg::Cfg, parser::parse};

fn run() -> Result<ExitCode, String> {
    let mut args = env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        return Err("usage: deadlock-analysis <source-file>".to_owned());
    };
    let path = PathBuf::from(path);
    let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let program = parse(&source).map_err(|e| format!("{}:{e}", path.display()))?;
    let result = analyze(&Cfg::build(&program));
    if let Some(cycle) = result.cycle {
        let names: Vec<_> = cycle
            .iter()
            .map(|id| program.locks[id.0].as_str())
            .collect();
        println!("possible deadlock: {}", names.join(" -> "));
        Ok(ExitCode::from(1))
    } else {
        println!("no lock-order cycle with distinct waiting threads");
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    run().unwrap_or_else(|e| {
        eprintln!("{e}");
        ExitCode::from(2)
    })
}
