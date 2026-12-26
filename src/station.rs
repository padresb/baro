//! One on-demand HTTPS GET for recent NOAA METAR strips. Only the selected
//! station identifier is sent. Raw reports and coordinates are never saved.
use crate::log::{Reading,STATIONS};
use violet::time;

pub fn get(station:usize,now:i64) -> Result<Vec<Reading>, &'static str> {
    let id=STATIONS.get(station).filter(|v|!v.0.is_empty()).ok_or("Choose a station")?.0;
    let url=format!("https://aviationweather.gov/api/data/metar?ids={id}&format=raw&hours=48");
    let response=violet::http::request_with_limit("GET",&url,&[("Accept","text/plain"),
        ("User-Agent","VioletWeatherLog/0.1 (github.com/padresb/baro)")],&[],256*1024)
        .map_err(|_|"Offline or access denied. Kept local data.")?;
    if response.status!=200 { return Err("Station unavailable. Kept local data."); }
    parse(&response.body,id,now)
}

// A raw METAR gives day-of-month and UTC time, with no month or year.
// Resolve only within the requested window, including a month rollover.
fn instant(text:&str,now:i64) -> Option<i64> {
    let s=text.strip_suffix('Z')?;
    if s.len()!=6 || !s.bytes().all(|b|b.is_ascii_digit()) {return None;}
    let d=s[..2].parse::<u32>().ok()?;
    let h=s[2..4].parse::<i64>().ok()?;
    let m=s[4..].parse::<i64>().ok()?;
    if h>=24 || m>=60 {return None;}
    for ago in 0..=2 {
        let day=now.div_euclid(86400)-ago;
        if time::civil(day).2==d {
            let t=day*86400+h*3600+m*60;
            return (t<=now && now-t<=48*3600).then_some(t);
        }
    }
    None
}

fn report(line:&str,id:&str,now:i64) -> Option<Reading> {
    if !line.is_ascii() || line.len()>2048 {return None;}
    let mut words=line.trim().trim_end_matches('=').split_whitespace();
    let first=words.next()?;
    let name=if matches!(first,"METAR"|"SPECI") {words.next()?} else {first};
    if name!=id {return None;}
    let at=instant(words.next()?,now)?;
    let (mut sky,mut wind,mut remarks)=(0,0,false);
    for word in words {
        if remarks {
            if let Some(raw)=word.strip_prefix("SLP") {
                if raw.len()!=3 || !raw.bytes().all(|b|b.is_ascii_digit()) {continue;}
                let p=raw.parse::<i32>().ok()?;
                let pressure=if p>=500 {9000+p} else {10000+p};
                return Some(Reading{at,pressure,wind,sky});
            }
            continue;
        }
        if word=="RMK" { remarks=true; continue; }
        if word.ends_with("KT") && word.len()>=7 {
            if let Ok(d @ 1..=360)=word[..3].parse::<usize>() {
                wind=((d*2+45)/90)%8+1;
            }
        }
        let condition=word.trim_start_matches(['-','+']);
        let kind=if condition.contains("SN"){5}
            else if condition.contains("RA")||condition.contains("DZ"){4}
            else if condition.starts_with("BKN")||condition.starts_with("OVC")||condition.starts_with("VV"){3}
            else if condition.starts_with("SCT")||condition.starts_with("FEW"){2}
            else if matches!(condition,"CLR"|"SKC"|"CAVOK"){1}
            else {0};
        sky=sky.max(kind);
    }
    None
}

pub fn parse(bytes:&[u8],id:&str,now:i64) -> Result<Vec<Reading>, &'static str> {
    let data=std::str::from_utf8(bytes).map_err(|_|"Couldn’t read station data.")?;
    let rows:Vec<_>=data.lines().take(500).filter_map(|line|report(line,id,now)).collect();
    if rows.is_empty() { Err("No sea-level readings. Check clock or station.") } else { Ok(rows) }
}
