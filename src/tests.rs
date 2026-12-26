use super::*;
use log::{STATIONS,forecast,tendency,Tendency};
use std::sync::atomic::{AtomicUsize,Ordering};

const NOW:i64=1_790_000_000;
fn sample(at:i64,p:i32) -> Reading {Reading {at,pressure:p,wind:1,sky:2}}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static N:AtomicUsize=AtomicUsize::new(0);
        let p=std::env::temp_dir().join(format!("baro-{}-{}",std::process::id(),N.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn app(&self)->App {App::new(&self.0,NOW,2)}
}
impl Drop for Scratch { fn drop(&mut self) {let _=fs::remove_dir_all(&self.0);} }

#[test]
fn storm_scenario_and_direction_corrections() {
    let mut log=Log::default();
    for (ago,p) in [(6,10230),(3,10150),(0,9900)] {log.push(sample(NOW-ago*3600,p));}
    let d=log.change().unwrap();
    assert_eq!(d,-250);
    assert_eq!(tendency(d),Tendency::FastFall);
    let last=log.last().unwrap();
    assert_eq!(forecast(last,d),"Rain, turning unsettled");
    assert_eq!(forecast(Reading{wind:5,..last},d),"Very unsettled with rain");
    assert_eq!(forecast(sample(NOW,10100),-30),"Showers increasing");
    assert_eq!(forecast(sample(NOW,10100),30),"Fair and improving");
    assert_eq!(forecast(sample(NOW,10100),0),"A chance of showers");
    for p in [8700,10850] { for d in [-40,0,40] {assert!(!forecast(sample(NOW,p),d).is_empty());} }
}

#[test]
fn tendency_edges_in_tenths() {
    use Tendency::*;
    for (d,t) in [(-36,FastFall),(-35,Fall),(-16,Fall),(-15,Steady),(15,Steady),(16,Rise),(35,Rise),(36,FastRise)] {
        assert_eq!(tendency(d),t);
    }
}

#[test]
fn three_hour_comparison_rejects_big_gaps_and_handles_uneven_sampling() {
    let mut l=Log::default();
    l.push(sample(NOW,10000));
    assert_eq!(l.change(),None);
    l.push(sample(NOW-14400,10050));
    l.push(sample(NOW-7200,10030));
    assert_eq!(l.change(),None);
    l.push(sample(NOW-9000,10030));
    l.push(sample(NOW-12600,10050));
    assert_eq!(l.change(),Some(-40));
    l.push(sample(NOW-10800,10051));
    assert_eq!(l.change(),Some(-51));
    l.push(sample(NOW-10800,10018));
    assert_eq!(l.change(),Some(-18));
}

#[test]
fn csv_and_preferences_round_trip_and_refuse_invalid_values() {
    let mut l=Log::default();
    for i in 0..100 {l.push(sample(NOW-i*3600,10000+i as i32));}
    assert_eq!(l.window(NOW).len(),49);
    assert_eq!(l.window(NOW-3600).len(),49);
    let csv=l.csv();
    assert_eq!(Log::parse(&csv),Some(l));
    assert!(Log::parse(csv.trim_end()).is_none());
    for data in ["x,10130,2,0","0,20000,0,0","0,9920,20,3","0,9920,0,6","0,9920,0,3,5"] {
        assert!(Log::parse(&format!("utc,hpa_tenths,wind,sky\n{data}\n")).is_none());
    }
    assert_eq!(log::station_index("station=1\n"),1);
    for s in ["station=13","station=987654","station=-1","bad"] {assert_eq!(log::station_index(s),0);}
}

#[test]
fn parses_raw_reports_at_a_year_boundary_without_altimeter_substitution() {
    let now=time::days_from_civil(2027,1,1)*86400+3600;
    let bytes=b"METAR KLAS 010053Z 36004KT 10SM CLR A3001 RMK AO2 SLP164\r\nKLAS 312353Z 22012G15KT -RA OVC010 A2921 RMK SLP987=\nKLAS 312352Z A2917\nKLAS 010101Z 24004KT RMK SLP050\nKJFK 010051Z RMK SLP190\nKLAS 302400Z RMK SLP777";
    let rows=station::parse(bytes,"KLAS",now).unwrap();
    assert_eq!(rows,vec![Reading{at:now-7*60,pressure:10164,wind:1,sky:1},
        Reading{at:now-67*60,pressure:9987,wind:6,sky:4}]);
    for bad in ["","NOT FOUND","KLAS 010000Z RMK SLP///","KLAS 290153Z RMK SLP121","KDEN 010001Z RMK SLP042"] {
        assert!(station::parse(bad.as_bytes(),"KLAS",now).is_err());
    }
}

#[test]
fn station_change_mid_request_never_mixes_logs() {
    let dir=Scratch::new();
    let mut a=dir.app();
    a.save_entry();
    let (tx,rx)=mpsc::channel();
    a.job=Some((1,rx));
    a.pick(3);
    tx.send(Ok(vec![sample(NOW,9876)])).unwrap();
    assert!(a.poll());
    assert!(a.log.rows.is_empty());
    a.pick(1);
    assert_eq!(a.log.last().unwrap().pressure,9876);
    let (tx,rx)=mpsc::channel();
    a.job=Some((1,rx));
    tx.send(Err("Offline")).unwrap();
    assert!(a.poll());
    assert_eq!(a.log.last().unwrap().pressure,9876);
    let reopened=dir.app();
    assert_eq!(reopened.station,1);
    assert_eq!(reopened.log,a.log);
    a.pick(0);
    assert_eq!(a.log.last().unwrap().pressure,10130);
}

#[test]
fn unreadable_field_log_is_preserved() {
    let dir=Scratch::new();
    let path=dir.0.join("manual.csv");
    fs::write(&path,b"cut short").unwrap();
    let mut a=dir.app();
    assert!(a.locked);
    a.save_entry();
    assert_eq!(fs::read(path).unwrap(),b"cut short");
}

fn tap(a:&mut App,x:i32,y:i32) {a.down(x,y);a.up(x,y);}
#[test]
fn dial_bounds_and_manual_edits_need_no_network() {
    let dir=Scratch::new();
    let mut a=dir.app();
    tap(&mut a,360,1200);
    assert_eq!(a.page,Page::Entry);
    a.down(206,480);
    assert!(a.drag(-1));
    assert_eq!(a.entry.pressure,8700);
    a.up(800,484);
    assert_eq!(a.entry.pressure,10850);
    tap(&mut a,220,620);
    assert_eq!(a.entry.pressure,10849);
    tap(&mut a,110,790);
    tap(&mut a,520,1000);
    tap(&mut a,404,1300);
    assert_eq!(a.page,Page::Trend);
    assert_eq!(a.log.last(),Some(Reading{pressure:10849,at:NOW,sky:1,wind:8}));
    for i in 1..STATIONS.len() {
        tap(&mut a,66,111);
        assert_eq!(a.page,Page::Stations);
        tap(&mut a,160+360*((i-1)%2) as i32,390+146*((i-1)/2) as i32);
        assert_eq!(a.station,i);
        assert!(a.job.is_none());
    }
}

#[test]
fn render_48_hour_plot_entry_and_offline_history() {
    let dir=Scratch::new();
    let mut a=dir.app();
    let mut c=violet::Canvas::new(720,1600);
    let f=Typography::load();
    for name in ["field","pressure","entry","stations","loglist"] {
        match name {
            "pressure"=>{
                for h in 0..=48 {
                    let p=10170+(15.*(h as f32*0.3).sin()) as i32-(h-38).max(0)*12;
                    a.log.push(Reading{at:NOW-(48-h as i64)*3600,pressure:p,sky:3,wind:5});
                }
                a.log.save(&dir.0,0).unwrap();
            }
            "entry"=>a.perform(Action::Page(Page::Entry)),
            "stations"=>a.perform(Action::Page(Page::Stations)),
            "loglist"=>a.perform(Action::Page(Page::History)),
            _=>{}
        }
        view::draw(&a,&mut c,&f);
        if name=="pressure" {assert!(c.px.iter().filter(|&&p|p==0xffaaf2d9).count()>1000);}
        if let Some(dir)=std::env::var_os("BARO_FRAMES") {
            let mut image=vec![0u8;54];image[..2].copy_from_slice(b"BM");
            for (off,v) in [(2,54+720*1600*3u32),(10,54),(14,40),(18,720),(22,1600)] {
                image[off..off+4].copy_from_slice(&v.to_le_bytes());
            }
            image[26]=1;image[28]=24;
            for row in c.px.chunks(720).rev() {
                for px in row { image.extend_from_slice(&px.to_le_bytes()[..3]); }
            }
            fs::write(Path::new(&dir).join(format!("{name}.bmp")),image).unwrap();
        }
    }
}

#[test]
fn station_sync_over_sdk_fixture() {
    // Use a child process to keep the SDK fixture local to this test.
    if std::env::var_os("BARO_FIXTURE_CHILD").is_none() {
        let status=std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","tests::station_sync_over_sdk_fixture"])
            .env("BARO_FIXTURE_CHILD","1")
            .env("VIOLET_FAKE_HTTP","KLAS 010053Z 18004KT CLR RMK SLP164\nKLAS 312153Z RMK SLP187")
            .status().unwrap();
        assert!(status.success());
        return;
    }
    assert!(std::env::var_os("VIOLET_FAKE_HTTP").is_some());
    let dir=Scratch::new();
    let mut a=dir.app();
    a.now=time::days_from_civil(2027,1,1)*86400+3600;
    a.pick(1);
    a.sync();
    let start=Instant::now();
    while !a.poll() {
        assert!(start.elapsed()<Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(a.log.change(),Some(-23));
    assert_eq!(dir.app().log,a.log);
    a.sync();
    assert!(a.job.is_none());
    assert_eq!(a.message,"Wait a minute between requests");
}

#[test]
fn guide_area_cannot_open_history_or_write_a_reading() {
    let dir = Scratch::new();
    let mut a = dir.app();
    assert_eq!(view::hit(&a,668,100), None);
    tap(&mut a,548,92);
    assert_eq!(a.page,Page::History);
    tap(&mut a,84,110);
    assert_eq!(a.page,Page::Trend);
    assert!(a.log.rows.is_empty());
    assert!(a.job.is_none());
}
