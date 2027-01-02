//! The Bell Below, the finished cartridge (#140).
pub mod cart;
pub mod check;
pub mod figures;
#[cfg(target_os = "linux")]
pub mod libretro;
pub mod music;
pub mod paint;
pub mod replay;
pub mod scenes;
pub mod search;
pub mod sim;
pub mod story;
pub mod truth;

use paint::{cut, reduce};

pub fn preview(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for s in scenes::all() {
        let rows = scenes::rows(&s);
        let (px, attrs) = s.top.dither();
        let mut cells = cut(&px, rows);
        let n = cells.len();
        let mut at = attrs.clone();
        if let Some(u) = &s.under {
            let (upx, uat) = u.dither();
            cells.extend(cut(&upx, rows));
            at.extend(uat);
        }
        let r = reduce(&cells, 256, &scenes::pinned(&s));
        println!("{:8} tiles {} -> {} worst {}", s.name, r.before, r.tiles.len(), r.worst);
        for (k, name) in ["", "-under"].iter().enumerate() {
            if k * n >= r.map.len() {
                break;
            }
            let mut out = format!("P6\n256 {}\n255\n", rows * 8).into_bytes();
            for y in 0..rows * 8 {
                for x in 0..256 {
                    let t = r.map[k * n + y / 8 * 32 + x / 8];
                    let c = r.tiles[usize::from(t)][y % 8 * 8 + x % 8];
                    let p = at[k * attrs.len() + y / 16 * 16 + x / 16];
                    let e = s.pal[usize::from(p)][usize::from(c)];
                    out.extend(crate::nes_emu::NES_PAL_RGB[usize::from(e)]);
                }
            }
            std::fs::write(dir.join(format!("{}{name}.ppm", s.name)), out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("preview") => preview(std::path::Path::new(args.get(1).ok_or("preview DIR")?)),
        Some("build") => {
            let rom = cart::build(std::path::Path::new(args.get(1).ok_or("build DIR")?))?;
            println!("{}", rom.display());
            Ok(())
        }
        Some("check") => check::check(args.get(1).is_some_and(|a| a == "quick")),
        Some("truth") => truth::report(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(400_000)),
        Some("search") => search::report(args.get(1).is_some_and(|a| a == "wide")),
        #[cfg(target_os = "linux")]
        Some("play") => check::play_core(std::path::Path::new(args.get(1).ok_or("play CORE ROM")?), std::path::Path::new(args.get(2).ok_or("play CORE ROM")?)),
        #[cfg(target_os = "linux")]
        Some("shot") if args.len() >= 5 => shot(&args[1..]),
        #[cfg(target_os = "linux")]
        Some("film") if args.len() >= 5 => film(&args[1..]),
        _ => Err("usage: bell-cart build DIR | check | preview DIR | play CORE ROM | shot CORE ROM OUT FRAMES [PRESSES] [RAM] | film CORE ROM DIR EVERY".into()),
    }
}

/// Development helper: shot CORE ROM OUT FRAME[,FRAME..] [START:MASK:FRAMES,..]
#[cfg(target_os = "linux")]
fn shot(a: &[String]) -> Result<(), String> {
    let mut c = libretro::Core::open(std::path::Path::new(&a[0]), std::path::Path::new(&a[1]), None)?;
    let at: Vec<u64> = a[3].split(',').filter_map(|f| f.parse().ok()).collect();
    let press: Vec<Vec<u64>> = a.get(4).map_or(vec![], |s| s.split(',').map(|e| e.split(':').filter_map(|v| v.parse().ok()).collect()).collect());
    for f in 0..=*at.iter().max().unwrap_or(&0) {
        let mask = press.iter().filter(|p| f >= p[0] && f < p[0] + p[2]).fold(0, |m, p| m | p[1] as u8);
        c.step(mask)?;
        if at.contains(&f) {
            let (w, h, px) = c.frame();
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            out.extend(px);
            std::fs::write(format!("{}-{f:05}.ppm", a[2]), out).map_err(|e| e.to_string())?;
        }
    }
    let ram = c.ram()?;
    println!("{} sync_miss={} lag={} frame={}", c.name, ram[0x27], ram[0x2D], ram[0x10]);
    if let Some(r) = a.get(5) {
        for r in r.split(',') {
            let (lo, n) = r.split_once('+').ok_or("LO+N")?;
            let (lo, n) = (usize::from_str_radix(lo, 16).map_err(|e| e.to_string())?, n.parse::<usize>().map_err(|e| e.to_string())?);
            println!("{lo:04X}: {:02X?}", &ram[lo..lo + n]);
        }
    }
    Ok(())
}

/// Development helper: film CORE ROM OUTDIR EVERY. Plays the whole-truth route
/// and keeps one frame in EVERY.
#[cfg(target_os = "linux")]
fn film(a: &[String]) -> Result<(), String> {
    let core = libretro::Core::open(std::path::Path::new(&a[0]), std::path::Path::new(&a[1]), None)?;
    let mut p = replay::Player::new(core)?;
    let (out, every) = (a[2].clone(), a[3].parse::<usize>().map_err(|e| e.to_string())?);
    p.watch = Some(Box::new(move |c: &libretro::Core, n| {
        if n % every == 0 {
            let (w, h, px) = c.frame();
            let mut f = format!("P6\n{w} {h}\n255\n").into_bytes();
            f.extend(px);
            let _ = std::fs::write(format!("{out}/{n:06}.ppm"), f);
        }
    }));
    let end = p.begin().and_then(|()| {
        for l in replay::WHOLE {
            p.act(l)?;
            println!("{l}: turn {} place {} frame {}", p.get("st_turn")?, p.get("st_place")?, p.log.len());
        }
        p.close("SHE DID NOT STOP")
    });
    println!("ending {end:?} frames {} sync_miss {} lag {}", p.log.len(), p.get("sync_miss")?, p.get("lag")?);
    Ok(())
}
