mod help;
mod log;
mod station;
mod view;

use log::{Log,Reading,SKIES,WIND};
use std::{io,fs,path::{Path,PathBuf},sync::mpsc::{self,Receiver,RecvTimeoutError},time::{Instant,Duration}};
use violet::{Screen,time,device::*,faceplate::Typography};

pub const SUBTITLE: &str = "Forecast weather from air pressure";
pub const GUIDE: &[(&str, &str)] = &[
    ("Log a reading",
     "Tap Add field entry. Enter sea-level pressure in hPa from a weather report, then set the wind direction and sky conditions. Save your note."),
    ("Find a station",
     "Choose a station and tap Sync station to request airport observations from NOAA. Field notes work offline and stay separate from each station."),
    ("Read the graph",
     "The dots plot 48 hours of readings. The ring marks the latest visible reading. Tap History for exact times and values."),
    ("Compare readings",
     "Take another reading three hours later. For example, a fall from 1015 to 1011 hPa shows as Falling fast."),
    ("Use the outlook",
     "The Zambretti estimate uses pressure, its trend and wind direction. Check official forecasts and alerts before making weather-sensitive plans."),
];

const ROOT:&str="/data/baro";
type Report=Result<Vec<Reading>,&'static str>;

#[derive(PartialEq,Debug,Clone,Copy)]
enum Page { Trend, Entry, Stations, History }
#[derive(PartialEq,Debug,Clone,Copy)]
enum Action { Page(Page), Pick(usize), Sync, Save, Adjust(i32), Dial, Sky(i32), Wind(i32), Older, Newer }

struct App {
    root:PathBuf,
    station:usize,
    log:Log,
    locked:bool,
    now:i64,
    city:usize,
    page:Page,
    offset:usize,
    entry:Reading,
    message:&'static str,
    pressed:Option<Action>,
    job:Option<(usize,Receiver<Report>)>,
    last_request:Option<Instant>,
}
impl App {
    fn new(dir:&Path,now:i64,city:usize) -> Self {
        let i=log::station_index(&fs::read_to_string(dir.join("prefs")).unwrap_or_default());
        let data=Log::load(dir,i);
        let locked=data.is_err();
        Self { root:dir.to_owned(),station:i,log:data.unwrap_or_default(),locked,now,city,
            page:Page::Trend,offset:0,entry:Reading{at:now,pressure:10130,wind:0,sky:0},
            message:"",pressed:None,job:None,last_request:None }
    }
    fn local(&self,t:i64)->time::Local<'static>{time::local(time::zone(self.city),t).unwrap()}
    fn pick(&mut self,i:usize) {
        let data=Log::load(&self.root,i);
        self.locked=data.is_err();
        self.log=data.unwrap_or_default();
        self.station=i;
        self.offset=0;
        self.page=Page::Trend;
        if log::atomic(&self.root,"prefs",&format!("station={i}\n")).is_err() {
            self.message="Couldn’t save source preference";
        }
    }
    fn save_entry(&mut self) {
        let Ok(mut log)=Log::load(&self.root,0) else {self.message="Unreadable field log. Save blocked.";return};
        self.entry.at=self.now;
        if log.last().is_some_and(|r| r.at>=self.now) {
            self.message="Check the clock or wait a second";return;
        }
        log.push(self.entry);
        if log.save(&self.root,0).is_err() { self.message="Couldn’t save. Check free space.";return; }
        self.message="Saved to field notes";
        self.pick(0);
    }
    fn sync(&mut self) {
        if self.station==0 || self.locked || self.job.is_some() {return;}
        if self.last_request.is_some_and(|t|t.elapsed()<Duration::from_secs(60)) {
            self.message="Wait a minute between requests";return;
        }
        let (tx,rx)=mpsc::channel();
        let (i,now)=(self.station,self.now);
        self.last_request=Some(Instant::now());
        self.job=Some((i,rx));
        std::thread::spawn(move || {let _=tx.send(station::get(i,now));});
    }
    fn poll(&mut self) -> bool {
        let Some((index,rx))=&self.job else {return false;};
        let i=*index;
        let result=match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty)=>return false,
            Err(_)=>Err("Request interrupted"),
            Ok(v)=>v,
        };
        self.job=None;
        let update=||->Result<(),&'static str>{
            let rows=result?;
            let mut log=Log::load(&self.root,i).map_err(|_|"Unreadable cache. Nothing replaced.")?;
            for r in rows {log.push(r);}
            log.save(&self.root,i).map_err(|_|"Couldn’t save station data.")
        };
        let done=update();
        if self.station==i {
            if let Ok(log)=Log::load(&self.root,i) { self.log=log; }
            self.message=done.err().unwrap_or("Station data updated");
        }
        true
    }
    fn perform(&mut self,k:Action) {
        self.message="";
        match k {
            Action::Page(p)=>{
                if p==Page::Entry {
                    self.entry=Log::load(&self.root,0).ok().and_then(|l| l.last())
                        .unwrap_or(Reading{at:self.now,pressure:10130,wind:0,sky:0});
                }
                self.offset=0;
                self.page=p;
            }
            Action::Pick(i)=>self.pick(i),
            Action::Sync=>self.sync(),
            Action::Save=>self.save_entry(),
            Action::Adjust(delta)=>self.entry.pressure=(self.entry.pressure+delta).clamp(8700,10850),
            Action::Dial=>{},
            Action::Sky(delta)=>self.entry.sky=(self.entry.sky as i32+delta).rem_euclid(SKIES.len() as i32) as usize,
            Action::Wind(delta)=>self.entry.wind=(self.entry.wind as i32+delta).rem_euclid(WIND.len() as i32) as usize,
            Action::Older=>if self.offset+8<self.log.rows.len(){self.offset+=8},
            Action::Newer=>self.offset=self.offset.saturating_sub(8),
        }
    }
    fn drag(&mut self,x:i32) -> bool {
        if self.pressed!=Some(Action::Dial) {return false;}
        self.entry.pressure=8700+((x.clamp(64,656)-64)*2150+296)/592;
        true
    }
    fn down(&mut self,x:i32,y:i32){
        self.pressed=view::hit(self,x,y);
        self.message="";
        self.drag(x);
    }
    fn up(&mut self,x:i32,y:i32){
        self.drag(x);
        if let Some(k)=self.pressed.take().filter(|&k|view::hit(self,x,y)==Some(k)) { self.perform(k); }
    }
}
fn main() -> io::Result<()> {
    let mut screen=Screen::open()?;
    let mut canvas=screen.canvas();
    let events=violet::events()?;
    let f=Typography::load();
    let city=violet::sys("get time.city").trim().parse().unwrap_or(0);
    let mut a=App::new(Path::new(ROOT),time::now_utc(),city);
    let mut dirty=true;
    let mut guide = help::Guide::default();
    loop {
        dirty|=a.poll();
        dirty |= guide.tick();
        if dirty {
            if !guide.open() { view::draw(&a,&mut canvas,&f); }
            guide.draw(&mut canvas,&f);
            screen.show_all(&canvas);
            dirty=false;
        }
        let wait=if a.job.is_some() {Duration::from_millis(120)} else {Duration::from_secs(60)};
        match events.recv_timeout(guide.wait(wait)) {
            Ok(e) if e.kind==LIFECYCLE=>{
                if e.value==QUIT {return Ok(());}
                guide.cancel_touch();
                a.pressed=None;
                a.now=time::now_utc();
                dirty|=e.focus_gained();
            }
            Ok(e) if guide.handle(&e,a.page==Page::Trend && a.pressed.is_none())=>dirty=true,
            Ok(e) if e.kind==TOUCH_DOWN=>{a.down(e.x,e.y);dirty=true;}
            Ok(e) if e.kind==TOUCH_MOVE=>{dirty|=a.drag(e.x);}
            Ok(e) if e.kind==TOUCH_UP=>{a.now=time::now_utc();a.up(e.x,e.y);dirty=true;}
            Err(RecvTimeoutError::Timeout)=>{
                let now=time::now_utc();
                dirty|=now/60!=a.now/60;
                a.now=now;
            }
            Err(RecvTimeoutError::Disconnected)=>return Ok(()),
            _=>{}
        }
    }
}
#[cfg(test)]
mod tests;
