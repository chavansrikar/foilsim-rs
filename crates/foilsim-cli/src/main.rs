//! FoilSim-RS native command-line interface.
//!
//! Examples:
//!   foilsim --alpha 6 --speed 30 --altitude 1000
//!   foilsim --shape cylinder --spin 3000 --speed 20
//!   foilsim --sweep
//!   foilsim --csv > surface.csv
//!   foilsim serve --dir web --port 8080

use foilsim_core::airfoil::ShapeKind;
use foilsim_core::atmosphere::Planet;
use foilsim_core::simulation::{SimConfig, Simulation};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
struct Opts {
    config: SimConfig,
    csv: bool,
    sweep: bool,
    help: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("serve") {
        let mut dir = PathBuf::from("web");
        let mut port = 8080u16;
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--dir" | "-d" if i + 1 < args.len() => {
                    dir = PathBuf::from(&args[i + 1]);
                    i += 2;
                }
                "--port" | "-p" if i + 1 < args.len() => {
                    port = args[i + 1].parse().unwrap_or(8080);
                    i += 2;
                }
                _ => i += 1,
            }
        }
        if let Err(e) = serve(&dir, port) {
            eprintln!("serve error: {e}");
            std::process::exit(1);
        }
        return;
    }

    let opts = match parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}");
            print_help();
            std::process::exit(1);
        }
    };
    if opts.help {
        print_help();
        return;
    }
    run(opts);
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts::default();
    let mut i = 0;
    let need = |i: usize, args: &[String], flag: &str| -> Result<String, String> {
        args.get(i + 1)
            .cloned()
            .ok_or_else(|| format!("{flag} needs a value"))
    };
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--alpha" | "-a" => {
                o.config.alpha_deg = need(i, args, a)?.parse().map_err(|_| "invalid alpha")?;
                i += 2;
            }
            "--speed" | "-v" => {
                o.config.speed = need(i, args, a)?.parse().map_err(|_| "invalid speed")?;
                i += 2;
            }
            "--altitude" | "--alt" | "-h" => {
                o.config.altitude = need(i, args, a)?.parse().map_err(|_| "invalid altitude")?;
                i += 2;
            }
            "--camber" => {
                o.config.camber = need(i, args, a)?
                    .parse::<f64>()
                    .map_err(|_| "invalid camber")?
                    / 100.0;
                i += 2;
            }
            "--thickness" => {
                o.config.thickness = need(i, args, a)?
                    .parse::<f64>()
                    .map_err(|_| "invalid thickness")?
                    / 100.0;
                i += 2;
            }
            "--chord" => {
                o.config.chord = need(i, args, a)?.parse().map_err(|_| "invalid chord")?;
                i += 2;
            }
            "--span" => {
                o.config.span = need(i, args, a)?.parse().map_err(|_| "invalid span")?;
                i += 2;
            }
            "--spin" => {
                o.config.spin_rpm = need(i, args, a)?.parse().map_err(|_| "invalid spin")?;
                i += 2;
            }
            "--density" => {
                o.config.custom_density =
                    need(i, args, a)?.parse().map_err(|_| "invalid density")?;
                o.config.planet = Planet::Custom;
                i += 2;
            }
            "--shape" | "-s" => {
                let v = need(i, args, a)?;
                o.config.shape = match v.as_str() {
                    "naca" | "airfoil" => ShapeKind::Airfoil,
                    "ellipse" => ShapeKind::Ellipse,
                    "plate" | "flat" => ShapeKind::FlatPlate,
                    "cylinder" | "ball" => ShapeKind::Cylinder,
                    _ => return Err(format!("unknown shape '{v}'")),
                };
                i += 2;
            }
            "--planet" | "-p" => {
                let v = need(i, args, a)?;
                o.config.planet = match v.as_str() {
                    "earth" => Planet::Earth,
                    "mars" => Planet::Mars,
                    "water" => Planet::Water,
                    "custom" => Planet::Custom,
                    _ => return Err(format!("unknown planet '{v}'")),
                };
                i += 2;
            }
            "--csv" => {
                o.csv = true;
                i += 1;
            }
            "--sweep" => {
                o.sweep = true;
                i += 1;
            }
            "--help" | "-?" => {
                o.help = true;
                i += 1;
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(o)
}

fn run(o: Opts) {
    let mut sim = Simulation::new();
    sim.config = o.config;
    sim.solve();
    let out = sim.output;

    if o.csv {
        println!("x,y,cp,v,upper");
        for p in &sim.surface {
            println!(
                "{:.6},{:.6},{:.6},{:.6},{}",
                p.x, p.y, p.cp, p.v, p.upper as u8
            );
        }
        return;
    }

    println!("FoilSim-RS  |  {} wing", sim.config.shape.name());
    println!("==========================================================");
    println!("  Angle of attack   {:>10.2} deg", sim.config.alpha_deg);
    println!("  Airspeed          {:>10.2} m/s", sim.config.speed);
    println!(
        "  Altitude          {:>10.0} m  ({})",
        sim.config.altitude,
        sim.config.planet.name()
    );
    println!(
        "  Chord / span      {:>10.2} m / {:.2} m",
        sim.config.chord, sim.config.span
    );
    println!("  Aspect ratio      {:>10.2}", out.aspect_ratio);
    println!("  Wing area         {:>10.2} m^2", out.area);
    println!("----------------------------------------------------------");
    println!(
        "  Lift coefficient  {:>10.4}   (2D: {:.4})",
        out.cl, out.cl_2d
    );
    println!("  Drag coefficient  {:>10.4}", out.cd);
    println!("  Lift              {:>10.1} N", out.lift);
    println!("  Drag              {:>10.1} N", out.drag);
    println!("  Lift / drag       {:>10.2}", out.ld);
    println!("  Reynolds number   {:>10.3e}", out.re);
    println!("  Mach number       {:>10.3}", out.mach);
    println!("  Dynamic pressure  {:>10.1} Pa", out.q);
    println!("  Stall angle       {:>10.2} deg", out.alpha_stall);
    println!("----------------------------------------------------------");
    println!(
        "  Air: rho {:.4} kg/m3   T {:.1} K   p {:.0} Pa   mu {:.3e} Pa.s   a {:.1} m/s",
        out.rho, out.temperature, out.pressure, out.viscosity, out.sound_speed
    );

    if o.sweep {
        println!();
        println!("  Alpha sweep  (Cl and Cd with the current corrections)");
        println!("  {:>6}  {:>8}  {:>8}", "alpha", "Cl", "Cd");
        for (a, cl, cd) in sim.sweep_alpha(-16.0, 16.0, 17) {
            println!("  {a:>6.1}  {cl:>8.3}  {cd:>8.4}");
        }
    }
}

fn print_help() {
    println!(
        r#"FoilSim-RS -- airfoil aerodynamics simulator

USAGE:
  foilsim [OPTIONS]
  foilsim serve [--dir web] [--port 8080]

OPTIONS:
  -a, --alpha <deg>      angle of attack (default 4)
  -v, --speed <m/s>      airspeed (default 30)
  -h, --alt <m>          altitude or depth (default 1000)
  -s, --shape <kind>     airfoil | ellipse | plate | cylinder
      --camber <pct>     camber, percent of chord (default 2)
      --thickness <pct>  thickness, percent of chord (default 12)
      --chord <m>        wing chord (default 1)
      --span <m>         wing span (default 6)
      --spin <rpm>       cylinder spin rate (default 1500)
  -p, --planet <name>    earth | mars | water | custom
      --density <kg/m3>  custom fluid density (implies --planet custom)
      --sweep            print a Cl/Cd sweep table
      --csv              print surface data as CSV
    -?, --help             this help

EXAMPLES:
  foilsim --alpha 6 --speed 30 --altitude 1000
  foilsim --shape cylinder --spin 3000 --speed 20
  foilsim --planet mars --speed 100 --sweep
  foilsim --csv > surface.csv
  foilsim serve --dir web --port 8080
"#
    );
}

// ---------------------------------------------------------------------------
// Minimal static file server (std only)
// ---------------------------------------------------------------------------

fn serve(dir: &Path, port: u16) -> std::io::Result<()> {
    let root = dir.canonicalize()?;
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!(
        "FoilSim-RS serving {} at http://127.0.0.1:{}  (Ctrl+C to stop)",
        root.display(),
        port
    );
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                if let Err(e) = handle_client(s, &root) {
                    eprintln!("request error: {e}");
                }
            }
            Err(e) => eprintln!("connection error: {e}"),
        }
    }
    Ok(())
}

fn handle_client(mut stream: TcpStream, root: &Path) -> std::io::Result<()> {
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let line = req.lines().next().unwrap_or_default();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let raw_path = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return respond(
            &mut stream,
            405,
            "text/plain; charset=utf-8",
            b"method not allowed",
        );
    }
    let path = raw_path.split('?').next().unwrap_or("/");
    let rel = if path == "/" {
        "index.html"
    } else {
        path.trim_start_matches('/')
    };

    let resolved = root.join(rel).canonicalize();
    let file = match resolved {
        Ok(p) if p.starts_with(root) && p.is_file() => p,
        _ => return respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found"),
    };
    let body = std::fs::read(&file)?;
    let ctype = content_type(&file);
    if method == "HEAD" {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes())?;
        return stream.flush();
    }
    respond(&mut stream, 200, ctype, &body)
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "csv" => "text/csv; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
