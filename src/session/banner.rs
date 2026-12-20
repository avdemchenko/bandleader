//! Terminal artwork for the interactive prompt. Two rows of the conductor share one cell.
use crate::{
    common::{git, redact, repository},
    run,
};
use std::{
    env,
    io::{self, IsTerminal},
};

const NAME: [&str; 6] = [
    r" ____                  _ _                _",
    r"|  _ \                | | |              | |",
    r"| |_) | __ _ _ __   __| | | ___  __ _  __| | ___ _ __",
    r"|  _ < / _` | '_ \ / _` | |/ _ \/ _` |/ _` |/ _ \ '__|",
    r"| |_) | (_| | | | | (_| | |  __/ (_| | (_| |  __/ |",
    r"|____/ \__,_|_| |_|\__,_|_|\___|\__,_|\__,_|\___|_|",
];

const MONO: [&str; 15] = [
    r"                  \|/",
    r"                  ( /",
    r"\          .---.  _||",
    r" \        /### | /##/",
    r"  \       |   '/###/",
    r"   \       \_.####/",
    r"  (^)    _/ >< \#|",
    r"   \#\__/##| .|##|",
    r"    \###/|#| .|##|",
    r"     '-' |#| .|##|",
    r"         |/\_/\##|",
    r"         |#######|",
    r"         |#######|",
    r"         |#######|",
    r"         |#######|",
];

const SMALL: [&str; 9] = [
    r"         \|/",
    r"\    .-. /#",
    r" \   ( )/#/",
    r" (\ _/><#/",
    r"  \#/|.##|",
    r"     |.##|",
    r"     |/\#|",
    r"     |###|",
    r"     |###|",
];

const CONDUCTOR: [&str; 30] = [
    "                  f f",
    "                  fpfp",
    "                 ppfpp",
    "                  ppps",
    "                   ss",
    "           rhhr    ww",
    "          hhhhhr  obbo",
    "          hpffph  okko",
    "          pfffpb  obbo",
    "          ppppp  obbo",
    "           ppss obbo",
    "           sswcobbo",
    "   pf    o+cwcjbbo",
    "   pps  obwbbwjbbo",
    "    wc ob+jwwjcwbo",
    "     obobbjwcjbbbo",
    "     obbbbjww+bbbo",
    "      obboowdjbkko",
    "       oo owwjbkko",
    "          owd+bbko",
    "          owwj+cdo",
    "          owcwdbko",
    "          oc+bbkko",
    "          obbbbkko",
    "          obbbbkko",
    "          obbbbkko",
    "          obbbbkko",
    "          obbbbkko",
    "          obbbbkko",
    "          obbbbkko",
];

fn color(pixel: u8) -> Option<u8> {
    Some(match pixel {
        b'f' => 223,
        b'p' => 216,
        b's' => 173,
        b'r' => 95,
        b'h' => 235,
        b'w' => 231,
        b'c' => 252,
        b'd' => 244,
        b'o' => 60,
        b'j' => 239,
        b'+' => 237,
        b'b' => 235,
        b'k' => 233,
        _ => return None,
    })
}

fn portrait(row: usize, ansi: bool) -> String {
    if !ansi {
        return format!("{:<22}", MONO[row]);
    }
    let pixel = |y: usize, x: usize| CONDUCTOR[y].as_bytes().get(x).copied().and_then(color);
    let mut art = String::new();
    for x in 0..22 {
        if x < 4 && row == x + 2 {
            art.push_str("\x1b[38;5;222m╲\x1b[0m");
            continue;
        }
        match (pixel(row * 2, x), pixel(row * 2 + 1, x)) {
            (None, None) => art.push(' '),
            (Some(a), Some(b)) if a != b => {
                art.push_str(&format!("\x1b[38;5;{a};48;5;{b}m▀\x1b[0m"))
            }
            (Some(a), Some(_)) => art.push_str(&format!("\x1b[38;5;{a}m█\x1b[0m")),
            (Some(a), None) => art.push_str(&format!("\x1b[38;5;{a}m▀\x1b[0m")),
            (None, Some(b)) => art.push_str(&format!("\x1b[38;5;{b}m▄\x1b[0m")),
        }
    }
    art
}

fn ansi() -> bool {
    io::stdout().is_terminal()
        && env::var_os("NO_COLOR").is_none()
        && env::var("TERM").as_deref() != Ok("dumb")
}

fn columns() -> usize {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: the kernel writes the terminal dimensions into a valid winsize.
    if unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) } == 0
        && size.ws_col > 0
    {
        return size.ws_col.into();
    }
    env::var("COLUMNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(80)
}

fn paint(value: &str, hue: u8, ansi: bool) -> String {
    if ansi {
        format!("\x1b[1;38;5;{hue}m{value}\x1b[0m")
    } else {
        value.to_owned()
    }
}

fn project() -> [String; 2] {
    if let Ok(root) = repository() {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        let head = git(&root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .or_else(|_| git(&root, &["rev-parse", "--short", "HEAD"]))
            .unwrap_or_default();
        let status = run::session_status(&root).unwrap_or_else(|e| format!("Cannot read run: {e}"));
        [format!("{name} · {}", head.trim()), status]
    } else {
        let current = env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        [current, "Outside Git · /cd <project>".into()]
    }
}

fn fit(value: &str, width: usize) -> String {
    let text = redact(value).replace(['\t', '\n'], " ");
    if width == 0 {
        String::new()
    } else if text.chars().count() <= width {
        text
    } else {
        text.chars()
            .take(width.saturating_sub(1))
            .chain(['…'])
            .collect()
    }
}

pub(super) fn context() {
    for line in project() {
        println!("  {}", fit(&line, columns().saturating_sub(2)));
    }
}

fn render(cols: usize, ansi: bool, info: &[String; 2], coordinator: &str) -> String {
    let pad = if cols >= 82 { "  " } else { "" };
    let width = cols.saturating_sub(pad.len());
    let mut rows = [const { String::new() }; 15];
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    let hues = [230, 229, 222, 215, 209, 208];
    let full = width >= 78;
    if full {
        for (i, line) in NAME.iter().enumerate() {
            rows[i + 1] = paint(line, hues[i], ansi);
        }
        rows[8] = paint(version, 244, ansi);
        rows[10] = paint(&fit(&info[0], width - 24), 80, ansi);
        rows[11] = fit(&info[1], width - 24);
        rows[13] = paint(&fit(coordinator, width - 24), 215, ansi);
    } else if width >= 44 {
        // The two words share one vertical stroke in the wide lettering.
        for (i, line) in NAME.iter().enumerate() {
            rows[i] = paint(&line[..25], hues[i], ansi);
            rows[i + 7] = paint(&line[24..], hues[i], ansi);
        }
        rows[14] = version.into();
    } else {
        rows[6] = paint(&fit("Bandleader", width), 222, ansi);
        rows[8] = fit(version, width);
    }
    let mut out = String::from("\n");
    for (i, row) in rows.iter().enumerate() {
        if width >= 54 {
            out.push_str(&format!("{pad}{}  {row}\n", portrait(i, ansi)));
        } else if width >= 24 {
            let icon = if (3..12).contains(&i) {
                SMALL[i - 3]
            } else {
                ""
            };
            if width >= 44 || !icon.is_empty() {
                out.push_str(&format!(
                    "{}  {row}\n",
                    paint(&format!("{icon:<12}"), 215, ansi)
                ));
            }
        } else if !row.is_empty() {
            out.push_str(&format!("{row}\n"));
        }
    }
    out.push('\n');
    if !full {
        for line in info {
            out.push_str(&format!("{pad}{}\n", fit(line, width)));
        }
        out.push_str(&format!("{pad}{}\n", fit(coordinator, width)));
        out.push('\n');
    }
    let hint = if width >= 62 {
        "Type a message   ·   /new   /linear   /status   /help   /exit"
    } else {
        "Chat · /new · /help · /exit"
    };
    out.push_str(&format!("{}\n\n", fit(hint, cols)));
    out
}

pub(super) fn show() {
    print!(
        "{}",
        render(columns(), ansi(), &project(), &super::chat::label())
    );
}

pub(super) fn prompt() -> &'static str {
    if ansi() {
        "\x1b[1;38;5;215mbandleader ›\x1b[0m "
    } else {
        "bandleader> "
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_fits_terminal_width_with_and_without_color() {
        let ansi_code = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
        let info = ["long-project ".repeat(12), "IT-87 · Completed".to_owned()];
        for width in [18, 24, 40, 44, 53, 54, 62, 77, 78, 80, 82, 132] {
            for ansi in [true, false] {
                let out = render(width, ansi, &info, "Coordinator · Astra · high");
                assert_eq!(out.contains('\x1b'), ansi);
                let visible = ansi_code.replace_all(&out, "");
                assert!(!visible.contains("[1;"));
                assert!(
                    visible.lines().all(|line| line.chars().count() <= width),
                    "{width}: {visible}"
                );
                assert!(visible.contains("IT-87"));
                if width >= 78 {
                    assert!(visible.contains(NAME[3]));
                    assert!(visible.contains(if ansi { "╲" } else { r"\|/" }));
                }
            }
        }
    }
}
