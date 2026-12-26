//! Pressure in tenths of a hectopascal at sea level. Keep independent
//! histories so a station switch never looks like a sudden weather change.
use std::{fs,io,path::Path,fmt::Write};

pub const STATIONS:[(&str,&str);13] = [
    ("","Field notes"), ("KLAS","Las Vegas"), ("KSNA","Santa Ana"), ("KSFO","San Francisco"),
    ("KLAX","Los Angeles"), ("KSEA","Seattle"), ("KDEN","Denver"), ("KORD","Chicago"),
    ("KJFK","New York"), ("KMIA","Miami"), ("KATL","Atlanta"), ("KDFW","Dallas"), ("KBOS","Boston"),
];
pub const SKIES:[&str;6]=["Unknown","Clear","Partly cloudy","Overcast","Rain","Snow"];
pub const WIND:[&str;9]=["Calm / variable","N","NE","E","SE","S","SW","W","NW"];

#[derive(Clone,Copy,PartialEq,Debug)]
pub struct Reading {
    pub at:i64,
    pub pressure:i32,
    pub wind:usize,
    pub sky:usize,
}

impl Reading {
    pub fn valid(self) -> bool {
        (0..=253402300799).contains(&self.at) && (8700..=10850).contains(&self.pressure)
            && self.wind<WIND.len() && self.sky<SKIES.len()
    }
}

#[derive(Default,Debug,PartialEq)]
pub struct Log { pub rows:Vec<Reading> }
impl Log {
    pub fn push(&mut self,r:Reading) {
        if !r.valid() { return; }
        match self.rows.binary_search_by_key(&r.at,|x| x.at) {
            Ok(i)=>self.rows[i]=r,
            Err(i)=>self.rows.insert(i,r),
        }
        if self.rows.len()>4096 { self.rows.remove(0); }
    }
    pub fn last(&self) -> Option<Reading> { self.rows.last().copied() }
    pub fn window(&self,now:i64) -> &[Reading] {
        let left=self.rows.partition_point(|x|x.at<now-48*3600);
        let right=self.rows.partition_point(|x|x.at<=now);
        &self.rows[left..right]
    }
    // Compare against an observation at 3 h, or interpolate only across
    // closely spaced readings. Do not project a few minutes into a 3 h trend.
    pub fn change(&self) -> Option<i32> {
        let r=self.last()?;
        let target=r.at-10800;
        let i=self.rows.partition_point(|x|x.at<target);
        let b=self.rows.get(i)?;
        let a=i.checked_sub(1).and_then(|j|self.rows.get(j));
        if b.at==target { return Some(r.pressure-b.pressure); }
        if let Some(a)=a {
            if b.at-a.at<=5400 {
                let p=a.pressure as f64+(b.pressure-a.pressure) as f64*(target-a.at) as f64/(b.at-a.at) as f64;
                return Some(r.pressure-p.round() as i32);
            }
            if target-a.at<=900 && target-a.at < b.at-target { return Some(r.pressure-a.pressure); }
        }
        (b.at-target<=900).then_some(r.pressure-b.pressure)
    }
    pub fn csv(&self) -> String {
        let mut s="utc,hpa_tenths,wind,sky\n".to_owned();
        for x in &self.rows { writeln!(s,"{},{},{},{}",x.at,x.pressure,x.wind,x.sky).unwrap(); }
        s
    }
    pub fn parse(csv:&str) -> Option<Self> {
        if !csv.ends_with('\n') || csv.len()>160_000 {return None;}
        let mut lines=csv.lines();
        if lines.next()? != "utc,hpa_tenths,wind,sky" {return None;}
        let mut log=Self::default();
        for line in lines {
            let mut fields=line.split(',');
            let r=Reading { at:fields.next()?.parse().ok()?,pressure:fields.next()?.parse().ok()?,
                wind:fields.next()?.parse().ok()?,sky:fields.next()?.parse().ok()? };
            if !r.valid() || fields.next().is_some() || log.last().is_some_and(|p|p.at>=r.at)
                || log.rows.len()>=4096 {return None;}
            log.rows.push(r);
        }
        Some(log)
    }
    fn file(station:usize) -> String {
        if station==0 {"manual.csv".to_owned()} else {format!("{}.csv",STATIONS[station].0)}
    }
    pub fn load(dir:&Path,station:usize) -> io::Result<Self> {
        match fs::read_to_string(dir.join(Self::file(station))) {
            Ok(s)=>Self::parse(&s).ok_or(io::ErrorKind::InvalidData.into()),
            Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(Self::default()),
            Err(e)=>Err(e),
        }
    }
    pub fn save(&self,dir:&Path,station:usize) -> io::Result<()> {
        atomic(dir,&Self::file(station),&self.csv())
    }
}

pub fn atomic(dir:&Path,name:&str,data:&str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp=dir.join(format!("{name}.tmp"));
    fs::write(&tmp,data)?;
    fs::rename(tmp,dir.join(name))
}

pub fn station_index(text:&str) -> usize {
    text.trim().strip_prefix("station=").and_then(|s|s.parse::<usize>().ok())
        .filter(|&i|i<STATIONS.len()).unwrap_or(0)
}

#[derive(PartialEq,Debug)]
pub enum Tendency { FastFall,Fall,Steady,Rise,FastRise }
pub fn tendency(d:i32) -> Tendency {
    match d { ..= -36=>Tendency::FastFall,-35..= -16=>Tendency::Fall,
        -15..=15=>Tendency::Steady,16..=35=>Tendency::Rise,_=>Tendency::FastRise }
}

// Northern hemisphere Zambretti variant documented by SAS Communities.
// Use integer arithmetic so exact pressure thresholds stay on the same side.
// Unknown or variable wind leaves the pressure forecast unadjusted.
pub fn forecast(r:Reading,d:i32) -> &'static str {
    const OUTLOOK:[&str;32]=[
        "Settled and clear","Fair conditions","Fair, then less settled",
        "Fair, showers later","Showers increasing","Rain developing","Rain likely to increase",
        "Rain, turning unsettled","Very unsettled with rain",
        "Settled and clear","Fair conditions","A chance of showers","Showers likely",
        "Showers with sunny spells","Variable with some rain","Occasional rain",
        "Frequent rain","Very unsettled with rain","Stormy with heavy rain",
        "Settled and clear","Fair conditions","Clearing skies","Fair and improving",
        "Possible early showers","Early showers clearing","Variable but improving",
        "Unsettled, clearing later","Improvement likely","Short dry intervals",
        "Unsettled with brief breaks","Storms may ease","Stormy with heavy rain",
    ];
    let wind=match r.wind {4..=6=>2,3|7=>1,_=>0};
    let (b,k,min,max)=match tendency(d) {
        Tendency::Fall|Tendency::FastFall=>(127,12,1,9),
        Tendency::Steady=>(144,13,10,19),
        Tendency::Rise|Tendency::FastRise=>(185,16,20,32),
    };
    let z=((1000*b-k*r.pressure).div_euclid(1000)+wind).clamp(min,max);
    OUTLOOK[z as usize-1]
}
