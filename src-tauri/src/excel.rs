//! Excel files (.xlsx) of the load history, the running programs and the play history. A real
//! workbook rather than CSV: Excel reads a comma CSV into one column where the decimal sign is
//! a comma.

use crate::loadlog::{self, Line, COLUMNS};
use crate::sessions::Session;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    /// Value and decimals.
    Num(f64, u8),
    /// Unix seconds, written as local time.
    Time(u64),
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub name: &'static str,
    pub columns: Vec<&'static str>,
    pub rows: Vec<Vec<Cell>>,
    /// Draw the first `n` value columns over the time in the first one.
    pub chart: Option<usize>,
}

/// One running process, as the Processes page lists it.
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub exe: Option<String>,
    pub cpu: f32,
    pub mem_mb: f32,
    pub priority: Option<&'static str>,
    pub cores: Option<u32>,
}

/// What the file is about, for its first sheet.
pub struct Machine {
    pub cpu: String,
    pub gpu: String,
    pub memory_mb: f32,
}

fn l(tr: &'static str, en: &'static str) -> &'static str {
    if crate::i18n::en() {
        en
    } else {
        tr
    }
}

/// Rounded, or the cell holds 60.400001525878906 behind the 60.4 it shows.
fn num(v: Option<f32>, decimals: u8) -> Cell {
    let unit = 10f64.powi(decimals as i32);
    v.filter(|v| v.is_finite()).map_or(Cell::Empty, |v| Cell::Num((v as f64 * unit).round() / unit, decimals))
}

fn text(s: &str) -> Cell {
    if s.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(s.into())
    }
}

/// Seconds per row: fine for an hour, still readable for a month.
fn row_seconds(span: u64) -> u64 {
    match span {
        0..=3600 => loadlog::ROW_S,
        3601..=86_400 => 60,
        86_401..=604_800 => 300,
        _ => 900,
    }
}

/// The load history between two moments (unix seconds).
pub fn loads(data_dir: &Path, from: u64, to: u64, machine: &Machine) -> Vec<Sheet> {
    let step = row_seconds(to.saturating_sub(from));
    let h = loadlog::history(data_dir, from, to, step);
    let mut rows = Vec::new();
    let mut gap = false;
    for i in 0..h.series[0].len() {
        let t = from + i as u64 * step;
        if h.series[loadlog::CPU][i].is_none() {
            // One row for the whole gap, so that a line drawn over the rows breaks there.
            if !rows.is_empty() && !gap {
                let mut r = vec![Cell::Time(t)];
                r.resize(COLUMNS + 1, Cell::Empty);
                r.push(Cell::Text(l("Kayıt yok", "Not recorded").into()));
                rows.push(r);
            }
            gap = true;
            continue;
        }
        gap = false;
        let mut r = vec![Cell::Time(t)];
        r.extend((0..COLUMNS).map(|c| num(h.series[c][i], if c <= loadlog::VRAM { 1 } else { 0 })));
        r.push(h.games.iter().find(|g| g.from < t + step && g.to > t).map_or(Cell::Empty, |g| text(&g.name)));
        rows.push(r);
    }
    if gap {
        rows.pop_if(|r| r[1] == Cell::Empty);
    }

    let (_, used) = loadlog::programs(data_dir, from, to);
    let row = |name: &'static str, a: Cell, b: Cell| vec![Cell::Text(name.into()), a, b];
    let stat = |name: &'static str, c: usize| row(name, num(h.stats[c].avg, 1), num(h.stats[c].max, 1));
    let summary = vec![
        row(l("Başlangıç", "From"), Cell::Time(from), Cell::Empty),
        row(l("Bitiş", "To"), Cell::Time(to), Cell::Empty),
        row(l("Kaydedilen süre (saat)", "Recorded (hours)"), Cell::Num(h.recorded_s as f64 / 3600.0, 1), Cell::Empty),
        row(l("İşlemci", "Processor"), text(&machine.cpu), Cell::Empty),
        row(l("Ekran kartı", "Graphics card"), text(&machine.gpu), Cell::Empty),
        row(l("Bellek (GB)", "Memory (GB)"), Cell::Num(machine.memory_mb as f64 / 1024.0, 0), Cell::Empty),
        row("", Cell::Text(l("Ortalama", "Average").into()), Cell::Text(l("En yüksek", "Highest").into())),
        stat("CPU %", loadlog::CPU),
        stat("GPU %", loadlog::GPU),
        stat("RAM %", loadlog::RAM),
        stat("VRAM %", loadlog::VRAM),
        stat("CPU °C", loadlog::CPU_TEMP),
        stat("GPU °C", loadlog::GPU_TEMP),
        stat("CPU W", loadlog::CPU_POWER),
        stat("GPU W", loadlog::GPU_POWER),
        stat("FPS", loadlog::FPS),
    ];

    let mut out = vec![
        Sheet { name: l("Özet", "Summary"), columns: vec![l("Yük kaydı", "Load history"), "", ""], rows: summary, chart: None },
        Sheet {
            name: l("Yükler", "Loads"),
            columns: vec![l("Saat", "Time"), "CPU %", "GPU %", "RAM %", "VRAM %", "CPU °C", "GPU °C", "CPU W", "GPU W", "FPS", l("Oyun", "Game")],
            rows,
            chart: Some(3),
        },
        Sheet {
            name: l("Programlar", "Programs"),
            columns: vec![
                l("Program", "Program"),
                l("Ortalama CPU %", "Average CPU %"),
                l("En yüksek CPU %", "Highest CPU %"),
                l("Ortalama RAM (MB)", "Average RAM (MB)"),
                l("En yüksek RAM (MB)", "Highest RAM (MB)"),
            ],
            rows: used.iter().map(|p| vec![text(&p.name), num(Some(p.cpu_avg), 1), num(Some(p.cpu_max), 1), num(Some(p.mem_avg_mb), 0), num(Some(p.mem_max_mb), 0)]).collect(),
            chart: None,
        },
    ];
    // Minute by minute only as long as a person could still scroll through it.
    if to.saturating_sub(from) <= 86_400 {
        let mut rows = Vec::new();
        loadlog::read(data_dir, from, to, |line| {
            if let Line::Minute(t, _, programs) = line {
                rows.extend(programs.iter().map(|p| vec![Cell::Time(t), text(&p.name), num(Some(p.cpu), 1), num(Some(p.mem_mb), 0)]));
            }
        });
        out.push(Sheet { name: l("Dakikalık programlar", "Programs by minute"), columns: vec![l("Saat", "Time"), l("Program", "Program"), "CPU %", "RAM (MB)"], rows, chart: None });
    }
    out
}

fn priority(p: &str) -> &str {
    match p {
        "idle" => l("Boşta", "Idle"),
        "belowNormal" => l("Normalin altı", "Below normal"),
        "normal" => "Normal",
        "aboveNormal" => l("Normalin üstü", "Above normal"),
        "high" => l("Yüksek", "High"),
        "realtime" => l("Gerçek zamanlı", "Realtime"),
        other => other,
    }
}

/// What runs right now: by program, and every process of its own.
pub fn processes(list: &[Process]) -> Vec<Sheet> {
    let mut by_name: HashMap<&str, (u32, f32, f32)> = HashMap::new();
    for p in list {
        let g = by_name.entry(&p.name).or_default();
        *g = (g.0 + 1, g.1 + p.cpu, g.2 + p.mem_mb);
    }
    let mut programs: Vec<_> = by_name.into_iter().collect();
    programs.sort_by(|(an, a), (bn, b)| b.1.total_cmp(&a.1).then(b.2.total_cmp(&a.2)).then(an.cmp(bn)));
    let mut each: Vec<&Process> = list.iter().collect();
    each.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem_mb.total_cmp(&a.mem_mb)));
    vec![
        Sheet {
            name: l("Programlar", "Programs"),
            columns: vec![l("Program", "Program"), l("İşlem sayısı", "Processes"), "CPU %", "RAM (MB)"],
            rows: programs.iter().map(|(name, (n, cpu, mem))| vec![text(name), Cell::Num(*n as f64, 0), num(Some(*cpu), 1), num(Some(*mem), 0)]).collect(),
            chart: None,
        },
        Sheet {
            name: l("İşlemler", "Processes"),
            columns: vec![l("Program", "Program"), "PID", "CPU %", "RAM (MB)", l("Öncelik", "Priority"), l("Çekirdek sayısı", "Cores"), l("Dosya", "File")],
            rows: each
                .iter()
                .map(|p| {
                    vec![
                        text(&p.name),
                        Cell::Num(p.pid as f64, 0),
                        num(Some(p.cpu), 1),
                        num(Some(p.mem_mb), 0),
                        text(p.priority.map(priority).unwrap_or("")),
                        p.cores.map_or(Cell::Empty, |n| Cell::Num(n as f64, 0)),
                        text(p.exe.as_deref().unwrap_or("")),
                    ]
                })
                .collect(),
            chart: None,
        },
    ]
}

/// The play history: a row per session, then the minutes of all of them.
pub fn sessions(list: &[Session]) -> Vec<Sheet> {
    use crate::playfps::Bound;
    let game = l("Oyun", "Game");
    let started = l("Başlangıç", "Started");
    let bound = |b: &Option<Bound>| match b {
        Some(Bound::Gpu) => text(l("Ekran kartı", "Graphics card")),
        Some(Bound::Cpu) => text(l("İşlemci ya da oyun", "Processor or game")),
        Some(Bound::Cap { .. }) => text(l("FPS sınırı", "FPS limit")),
        Some(Bound::Mixed) => text(l("Değişken", "Mixed")),
        None => Cell::Empty,
    };
    let mut out = vec![
        Sheet {
            name: l("Oturumlar", "Sessions"),
            columns: vec![
                game,
                started,
                l("Süre (dk)", "Played (min)"),
                l("Ortalama FPS", "Average FPS"),
                l("%1 Low", "1% low"),
                l("FPS'i sınırlayan", "Limited by"),
                l("Ortalama CPU %", "Average CPU %"),
                l("Ortalama GPU %", "Average GPU %"),
                l("En yüksek CPU °C", "Highest CPU °C"),
                l("En yüksek GPU °C", "Highest GPU °C"),
                l("Ortalama CPU W", "Average CPU W"),
                l("Ortalama GPU W", "Average GPU W"),
            ],
            rows: list
                .iter()
                .map(|s| {
                    let s = &s.summary;
                    vec![
                        text(&s.game),
                        Cell::Time(s.started_at / 1000),
                        Cell::Num(s.played_s as f64 / 60.0, 1),
                        num(s.fps.map(|f| f.avg), 1),
                        num(s.fps.map(|f| f.low1), 1),
                        bound(&s.bound),
                        num(s.avg_cpu, 1),
                        num(s.avg_gpu, 1),
                        num(s.max_cpu_temp_c, 0),
                        num(s.max_gpu_temp_c, 0),
                        num(s.avg_cpu_power_w, 0),
                        num(s.avg_gpu_power_w, 0),
                    ]
                })
                .collect(),
            chart: None,
        },
        Sheet { name: l("Dakika dakika", "By minute"), columns: vec![game, started, l("Dakika", "Minute"), "FPS", "CPU %", "GPU %", "RAM %", "CPU °C", "GPU °C"], rows: vec![], chart: None },
    ];
    out[1].rows = list
        .iter()
        .flat_map(|s| {
            s.series.iter().enumerate().map(|(i, p)| {
                vec![
                    text(&s.summary.game),
                    Cell::Time(s.summary.started_at / 1000),
                    Cell::Num(i as f64 + 1.0, 0),
                    num(p.fps, 0),
                    num(p.cpu, 1),
                    num(p.gpu, 1),
                    num(p.ram, 1),
                    num(p.cpu_temp_c, 0),
                    num(p.gpu_temp_c, 0),
                ]
            })
        })
        .collect();
    out
}

/// First and last mark of a time axis and the seconds between two marks, all on round times.
/// Takes and returns local seconds.
fn time_axis(from: i64, to: i64) -> (i64, i64, i64) {
    const STEPS: [i64; 15] = [60, 120, 300, 600, 900, 1800, 3600, 7200, 10_800, 21_600, 43_200, 86_400, 172_800, 432_000, 864_000];
    let ends = |s: i64| (from.div_euclid(s) * s, ((to + s - 1).div_euclid(s) * s).max(from.div_euclid(s) * s + s));
    let step = STEPS.into_iter().find(|&s| { let (a, b) = ends(s); (b - a) / s <= 9 }).unwrap_or(STEPS[14]);
    let (a, b) = ends(step);
    (a, b, step)
}

/// Writes the workbook; times are shifted by `offset_ms` to local time.
pub fn write(path: &Path, sheets: &[Sheet], offset_ms: i64) -> Result<(), String> {
    build(sheets, offset_ms)
        .and_then(|mut book| book.save(path))
        .map_err(|e| format!("Excel dosyası yazılamadı; Excel'de açıksa kapatıp yeniden deneyin. ({e})"))
}

fn build(sheets: &[Sheet], offset_ms: i64) -> Result<rust_xlsxwriter::Workbook, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Chart, ChartFormat, ChartLegendPosition, ChartLine, ChartType, Color, ExcelDateTime, Format, Workbook};
    let at = |t: u64| ExcelDateTime::from_timestamp(t as i64 + offset_ms / 1000);
    let time = Format::new().set_num_format(l("dd.mm.yyyy hh:mm:ss", "yyyy-mm-dd hh:mm:ss"));
    let head = Format::new().set_bold().set_font_color(Color::White).set_background_color(Color::RGB(0x0F766E));
    let decimals = [Format::new().set_num_format("0"), Format::new().set_num_format("0.0")];

    let mut book = Workbook::new();
    for s in sheets {
        let w = book.add_worksheet().set_name(s.name)?;
        for (c, title) in s.columns.iter().enumerate() {
            w.write_string_with_format(0, c as u16, *title, &head)?;
        }
        for (r, row) in s.rows.iter().enumerate() {
            let r = r as u32 + 1;
            for (c, cell) in row.iter().enumerate() {
                let c = c as u16;
                match cell {
                    Cell::Empty => {}
                    // Never read as a formula, whatever a program calls itself.
                    Cell::Text(t) => {
                        w.write_string(r, c, t)?;
                    }
                    Cell::Num(v, d) => {
                        w.write_number_with_format(r, c, *v, &decimals[(*d as usize).min(1)])?;
                    }
                    Cell::Time(t) => {
                        w.write_datetime_with_format(r, c, at(*t)?, &time)?;
                    }
                }
            }
        }
        w.autofit();
        // Autofit measures a date as the number behind it, which leaves ##### on the screen.
        for (c, cell) in s.rows[..s.rows.len().min(1)].iter().flatten().enumerate() {
            if matches!(cell, Cell::Time(_)) {
                w.set_column_width(c as u16, 19)?;
            }
        }
        w.set_freeze_panes(1, 0)?;
        let last = s.rows.len() as u32;
        // A sheet without column names is read, not sorted.
        if last > 0 && s.columns.iter().all(|c| !c.is_empty()) {
            w.autofilter(0, 0, last, s.columns.len() as u16 - 1)?;
        }
        let (Some(n), Some(Cell::Time(from)), Some(Cell::Time(to))) = (s.chart, s.rows.first().map(|r| &r[0]), s.rows.last().map(|r| &r[0])) else { continue };
        // Over real time, so that a gap is as wide as it was long.
        let mut chart = Chart::new(ChartType::ScatterStraight);
        for (c, color) in (1..=n as u16).zip([0x12A594, 0x5A8FF0, 0xC9833A]) {
            chart
                .add_series()
                .set_name((s.name, 0, c))
                .set_categories((s.name, 1, 0, last, 0))
                .set_values((s.name, 1, c, last, c))
                .set_format(ChartFormat::new().set_line(ChartLine::new().set_color(Color::RGB(color)).set_width(1.5)));
        }
        let local = |t: u64| t as i64 + offset_ms / 1000;
        let (first, end, step) = time_axis(local(*from), local(*to));
        let grid = ChartLine::new().set_color(Color::RGB(0xD9DEE3)).set_width(0.75).clone();
        chart
            .x_axis()
            .set_min_date(ExcelDateTime::from_timestamp(first)?)
            .set_max_date(ExcelDateTime::from_timestamp(end)?)
            .set_major_unit(step as f64 / 86_400.0)
            .set_num_format(if step >= 86_400 { "dd.mm" } else if step >= 21_600 { "dd.mm hh:mm" } else { "hh:mm" });
        chart.y_axis().set_min(0).set_max(100).set_major_unit(20).set_num_format("0\"%\"").set_major_gridlines_line(&grid);
        chart.legend().set_position(ChartLegendPosition::Top);
        chart.set_width(900).set_height(360);
        w.insert_chart(1, s.columns.len() as u16 + 1, &chart)?;
    }
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{Point, SessionFps, Summary};

    const T0: u64 = 1_798_880_400;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("pcm-excel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(loadlog::dir(&d)).unwrap();
        d
    }

    fn machine() -> Machine {
        Machine { cpu: "CPU X".into(), gpu: "GPU Y".into(), memory_mb: 32768.0 }
    }

    /// Two stretches of ten minutes with half an hour without a record between them.
    fn recorded(name: &str) -> std::path::PathBuf {
        let d = temp(name);
        let mut text = String::new();
        for m in (0..10).chain(40..50) {
            for s in 0..6 {
                text += &format!("L\t{}\t{}\t80\t50\t25\t60\t70\t90\t200\t\n", T0 + m * 60 + s * 10, if m < 10 { 20 } else { 40 });
            }
            text += &format!("P\t{}\t{}\tgame.exe\t12.5\t4096\tchrome.exe\t2\t1024\n", T0 + m * 60, if m >= 40 { "Hades" } else { "" });
        }
        std::fs::write(loadlog::dir(&d).join("load-2027-01-02.tsv"), text).unwrap();
        d
    }

    fn rows_fit(sheets: &[Sheet]) {
        for s in sheets {
            assert!(!s.rows.is_empty(), "{} is empty", s.name);
            for r in &s.rows {
                assert_eq!(r.len(), s.columns.len(), "{}", s.name);
            }
        }
    }

    #[test]
    fn a_stretch_of_the_load_history() {
        let d = recorded("loads");
        let s = loads(&d, T0, T0 + 7200, &machine());
        rows_fit(&s);
        assert_eq!(s.iter().map(|s| s.name).collect::<Vec<_>>(), ["Özet", "Yükler", "Programlar", "Dakikalık programlar"]);
        let t = &s[1];
        assert_eq!(t.chart, Some(3));
        // Two hours: a row per minute, and one that says that nothing was recorded.
        assert_eq!(t.rows.len(), 21);
        assert_eq!(t.rows[0][..4], [Cell::Time(T0), Cell::Num(20.0, 1), Cell::Num(80.0, 1), Cell::Num(50.0, 1)]);
        assert_eq!(t.rows[10][..3], [Cell::Time(T0 + 600), Cell::Empty, Cell::Empty]);
        assert_eq!(t.rows[10].last(), Some(&Cell::Text("Kayıt yok".into())));
        assert_eq!(t.rows[11][0], Cell::Time(T0 + 2400));
        assert_eq!(t.rows[11].last(), Some(&Cell::Text("Hades".into())));
        assert_eq!(s[2].rows[0][..2], [Cell::Text("game.exe".into()), Cell::Num(12.5, 1)]);
        assert_eq!(s[3].rows.len(), 40);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_long_stretch_has_coarser_rows_and_no_minutes() {
        let d = recorded("long");
        let s = loads(&d, T0, T0 + 30 * 86_400, &machine());
        assert_eq!(s.len(), 3);
        assert!(s[1].rows.len() <= 5, "{}", s[1].rows.len());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn running_programs_together_and_one_by_one() {
        let p = |pid, name: &str, cpu, mem_mb| Process { pid, name: name.into(), exe: None, cpu, mem_mb, priority: Some("high"), cores: Some(16) };
        let s = processes(&[p(1, "a.exe", 1.0, 10.0), p(2, "b.exe", 5.0, 20.0), p(3, "a.exe", 9.0, 30.0)]);
        rows_fit(&s);
        assert_eq!(s[0].rows[0], [Cell::Text("a.exe".into()), Cell::Num(2.0, 0), Cell::Num(10.0, 1), Cell::Num(40.0, 0)]);
        assert_eq!(s[1].rows.len(), 3);
        assert_eq!(s[1].rows[0][1], Cell::Num(3.0, 0), "the busiest process first");
    }

    fn session() -> Session {
        let point = |cpu| Point { fps: Some(60.0), cpu_temp_c: Some(70.0), gpu_temp_c: None, cpu, gpu: None, ram: Some(40.0) };
        Session {
            summary: Summary {
                id: "gs-1".into(),
                game_id: "g".into(),
                game: "Hades".into(),
                started_at: T0 * 1000,
                ended_at: (T0 + 180) * 1000,
                played_s: 150,
                fps: Some(SessionFps { avg: 60.4, low1: 48.0 }),
                skipped_s: Some(0),
                bound: None,
                avg_cpu: Some(30.0),
                avg_gpu: None,
                avg_cpu_temp_c: None,
                max_cpu_temp_c: Some(81.0),
                avg_gpu_temp_c: None,
                max_gpu_temp_c: None,
                avg_cpu_power_w: None,
                avg_gpu_power_w: None,
                limited: None,
            },
            series: vec![point(Some(33.0)), point(None)],
        }
    }

    #[test]
    fn play_history_with_its_minutes() {
        let s = sessions(&[session()]);
        rows_fit(&s);
        assert_eq!(s[0].rows[0][..5], [Cell::Text("Hades".into()), Cell::Time(T0), Cell::Num(2.5, 1), Cell::Num(60.4, 1), Cell::Num(48.0, 1)]);
        assert_eq!(s[1].rows.len(), 2);
        assert_eq!(s[1].rows[1][..5], [Cell::Text("Hades".into()), Cell::Time(T0), Cell::Num(2.0, 0), Cell::Num(60.0, 0), Cell::Empty]);
    }

    #[test]
    fn the_time_axis_has_round_marks() {
        let (h, day) = (3600, 86_400);
        // 09:53 to 10:43: marks every ten minutes from 09:50 to 10:50.
        assert_eq!(time_axis(20 * day + 9 * h + 53 * 60, 20 * day + 10 * h + 43 * 60), (20 * day + 9 * h + 50 * 60, 20 * day + 10 * h + 50 * 60, 600));
        // A day, then a month.
        assert_eq!(time_axis(20 * day + 13 * h, 21 * day + 13 * h), (20 * day + 12 * h, 21 * day + 15 * h, 3 * h));
        assert_eq!(time_axis(20 * day, 50 * day), (20 * day, 50 * day, 5 * day));
        // A single reading still gets an axis.
        assert_eq!(time_axis(20 * day, 20 * day), (20 * day, 20 * day + 60, 60));
    }

    /// PCM_EXCEL_OUT names a folder that keeps the files, to open them in another program.
    #[test]
    fn the_files_are_written() {
        let d = recorded("files");
        let out = std::env::var("PCM_EXCEL_OUT").map(Into::into).unwrap_or(d.clone());
        let p = Process { pid: 7, name: "=1+1".into(), exe: Some("C:\\x.exe".into()), cpu: 1.0, mem_mb: 2.0, priority: None, cores: None };
        for (name, sheets) in [("loads", loads(&d, T0, T0 + 7200, &machine())), ("processes", processes(&[p])), ("sessions", sessions(&[session()]))] {
            let path = out.join(format!("{name}.xlsx"));
            write(&path, &sheets, 3 * 3_600_000).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.starts_with(b"PK") && bytes.len() > 3000, "{name}");
        }
        let e = write(&out.join("no such folder").join("x.xlsx"), &[], 0).unwrap_err();
        assert!(e.starts_with("Excel dosyası yazılamadı"), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
