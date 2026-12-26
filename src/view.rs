use crate::{Action,App,Page as Screen,log::{self,SKIES,STATIONS,WIND,Tendency}};
use violet::{Canvas,Rect,faceplate::{self as fp,studio as st,Typography}};
use Action::*;

const PAPER:u32=0xfff7f6f2;
const INK:u32=0xff1d302e;
const GREY:u32=0xff525f5d;
const LIGHT:u32=0xffe7e9e3;
const SEA:u32=0xff123c3a;
const MINT:u32=0xffaaf2d9;
const CLOUD:u32=0xffb9d0ca;
const CREAM:u32=0xfffffefa;
const PEACH:u32=0xffffba92;

pub fn hit(a:&App,x:i32,y:i32) -> Option<Action> {
    if !(8..712).contains(&x) || !(66..1496).contains(&y) {return None;}
    let (x,y)=(x/2,y/2);
    if y<82 && x<85 {
        return Some(Page(if a.page==Screen::Trend {Screen::Stations} else {Screen::Trend}));
    }
    match a.page {
        Screen::Trend=>match y {
            32..=77 if (238..310).contains(&x)=>Some(Page(Screen::History)),
            86..=136=>Some(Page(Screen::Stations)),
            575..=639=>Some(Page(Screen::Entry)),
            647..=704 if a.station==0=>Some(Page(Screen::Stations)),
            647..=704 if a.job.is_none() && !a.locked=>Some(Sync),
            _=>None,
        },
        Screen::Entry=>match y {
            210..=282=>Some(Dial),
            290..=343=>Some(Adjust([-10,-1,1,10][((x-4)/88) as usize])),
            379..=447=>Some(Wind(if x<120 {-1}else{1})),
            473..=544=>Some(Sky(if x<120 {-1}else{1})),
            630..=697=>Some(Save),
            _=>None,
        },
        Screen::History=>match y {
            642..=700 if x<180 && a.offset>0=>Some(Newer),
            642..=700 if x>=180 && a.offset+8<a.log.rows.len()=>Some(Older),
            _=>None,
        },
        Screen::Stations=>match y {
            87..=144=>Some(Pick(0)),
            175..=612=>Some(Pick(1+((y-175)/73*2+x/180) as usize)),
            _=>None,
        },
    }
}

fn small(c:&mut Canvas,f:&Typography,s:&str,x:f32,y:f32,col:u32) {
    f.label_mid(c,fp::t().caption,s,x-75.,x+75.,y,col);
}
fn mid(c:&mut Canvas,f:&Typography,s:&str,x:f32,y:f32,col:u32) {
    st::words_centred(c,f,s,x,y,col);
}
fn card(c:&mut Canvas,x:f32,y:f32,w:f32,h:f32,col:u32) {
    c.round_rect(st::rect(x,y,w,h),36.,col);
}
fn button(c:&mut Canvas,f:&Typography,s:&str,x:f32,y:f32,w:f32,h:f32,dark:bool) {
    card(c,x,y,w,h,if dark { SEA } else { LIGHT });
    mid(c,f,s,x+w/2.,y+(h-21.)/2.,if dark {CREAM} else {INK});
}
fn figure(c:&mut Canvas,f:&Typography,p:i32,y:f32,col:u32) {
    let style=fp::Style{size:43.,line:51.,weight:500,..fp::t().heading};
    let val=format!("{:.1}",p as f32/10.);
    f.label_mid(c,style,&val,58.,302.,y,col);
}

fn graph(a:&App,c:&mut Canvas,f:&Typography) {
    let samples=a.log.window(a.now);
    let mut low=samples.iter().map(|s|s.pressure).min().unwrap_or(10000);
    let mut high=samples.iter().map(|s|s.pressure).max().unwrap_or(10100);
    if high-low<40 {
        let mid=(high+low)/2;
        low=mid-20;high=mid+20;
    }
    for (y,value) in [(704,high),(801,(high+low)/2),(898,low)] {
        if !samples.is_empty() || y!=801 {
            for x in (56..590).step_by(16) {c.circle(x as f32,y as f32,1.6,0xff507572);}
        }
        if !samples.is_empty() { small(c,f,&format!("{:.0}",value as f32/10.),318.,y as f32/2.-8.,CLOUD); }
    }
    if samples.is_empty() {
        mid(c,f,"No readings in the last 48 h",180.,387.,CLOUD);
    }
    let mut prev:Option<(i64,f32,f32)>=None;
    for r in samples {
        let x=56.+532.*((r.at-(a.now-172800)) as f32/172800.);
        let y=898.-194.*(r.pressure-low) as f32/(high-low) as f32;
        if let Some((time,px,py))=prev {
            if r.at-time<=4*3600 {
                let count=((x-px).hypot(y-py)/8.).ceil() as i32;
                for j in 1..count {
                    let t=j as f32/count as f32;
                    c.circle(px+(x-px)*t,py+(y-py)*t,2.3,0xff83b7a6);
                }
            }
        }
        c.circle(x,y,4.4,MINT);
        prev=Some((r.at,x,y));
    }
    if let Some((_,x,y))=prev { c.circle(x,y,9.,CREAM);c.circle(x,y,5.,MINT); }
    for (label,x) in [("−48 h",40.),("−24 h",161.),("Now",287.)] { small(c,f,label,x,466.,CLOUD); }
}

fn trend(a:&App,c:&mut Canvas,f:&Typography) {
    let (code,city)=STATIONS[a.station];
    let title=if code.is_empty() {city.to_owned()} else {format!("{city}   {code}")};
    button(c,f,&format!("{title}   ›"),10.,86.,340.,47.,false);
    card(c,10.,143.,340.,416.,SEA);
    if let Some(r)=a.log.last() {
        let age=a.now-r.at;
        let caption=if age<0 {"Check clock".to_string()} else if age<60 {"Just now".to_string()}
            else if age<3600 {format!("{} min ago",age/60)} else {format!("{} h ago",age/3600)};
        small(c,f,&format!("Sea level · hPa    /    {caption}"),180.,162.,CLOUD);
        figure(c,f,r.pressure,182.,CREAM);
        let change=a.log.change();
        if let Some(d)=change {
            let (dx,dy,word,col)=match log::tendency(d) {
                Tendency::FastFall=>(0.,1.,"Falling fast",PEACH),
                Tendency::Fall=>(0.707,0.707,"Falling",PEACH),
                Tendency::Steady=>(1.,0.,"Steady",MINT),
                Tendency::Rise=>(0.707,-0.707,"Rising",MINT),
                Tendency::FastRise=>(0.,-1.,"Rising fast",MINT),
            };
            // The bundled UI font lacks several diagonal arrows.
            let label=format!("{word}   {:+.1} hPa / 3 h",d as f32/10.);
            mid(c,f,&label,192.,246.,col);
            let x=356.-f.width(st::text_style(),&label);
            let (tip_x,tip_y)=(x+dx*13.,512.+dy*13.);
            c.line(x-dx*13.,512.-dy*13.,tip_x,tip_y,4.,col);
            for wing in [-9.,9.] {
                c.line(tip_x-dx*10.+dy*wing,tip_y-dy*10.-dx*wing,tip_x,tip_y,4.,col);
            }
        } else { mid(c,f,"Waiting for a 3 h comparison",180.,246.,CLOUD); }
        let outlook=if !(0..=10800).contains(&age) {"Update for a fresh outlook"}
            else if let Some(d)=change {log::forecast(r,d)}
            else {"Add a reading three hours later"};
        mid(c,f,outlook,180.,285.,CREAM);
        small(c,f,&format!("{}   ·   Wind {}",SKIES[r.sky],WIND[r.wind]),180.,508.,CLOUD);
    } else {
        mid(c,f,if a.locked {"Unreadable log"} else {"Start a pressure trend"},180.,194.,CREAM);
        if a.locked {
            small(c,f,"Existing file preserved.",180.,237.,MINT);
        } else if a.station==0 {
            small(c,f,"Tap Add field entry to log pressure.",180.,237.,MINT);
            small(c,f,"Repeat in three hours to see the change.",180.,265.,CLOUD);
        } else {
            small(c,f,"Tap Sync station to load readings.",180.,237.,MINT);
            small(c,f,"Each station has a separate history.",180.,265.,CLOUD);
        }
        small(c,f,"Pressure · hPa",180.,508.,CLOUD);
    }
    graph(a,c,f);
    button(c,f,"Add field entry",10.,575.,340.,62.,a.station==0);
    let sync=if a.station==0 {"Choose a station"} else if a.job.is_some() {"Syncing…"} else {"Sync station"};
    button(c,f,sync,10.,647.,340.,57.,a.station!=0);
}

fn edit(a:&App,c:&mut Canvas,f:&Typography) {
    small(c,f,"Sea-level pressure in hPa",180.,106.,GREY);
    figure(c,f,a.entry.pressure,143.,INK);
    let x=64+592*(a.entry.pressure-8700)/2150;
    c.round_rect(Rect::new(64,485,656,495),5.,0xffb8c6bf);
    c.round_rect(Rect::new(64,485,x.max(65),495),5.,SEA);
    c.circle(x as f32,490.,23.,SEA);
    for (i,t) in ["−1","−0.1","+0.1","+1"].iter().enumerate() {
        button(c,f,t,10.+86.*i as f32,290.,82.,54.,false);
    }
    for (y,key,value) in [(379.,"Wind from",WIND[a.entry.wind]),(473.,"Sky",SKIES[a.entry.sky])] {
        card(c,10.,y,340.,69.,LIGHT);
        for (x,label) in [(41.,"‹"),(319.,"›")] {mid(c,f,label,x,y+24.,INK);}
        small(c,f,key,180.,y+9.,GREY);
        mid(c,f,value,180.,y+34.,INK);
    }
    let t=a.local(a.now);
    small(c,f,&format!("{} · {} {}",t.date(),t.time(),t.offset.name),180.,580.,GREY);
    button(c,f,"Save to field notes",10.,630.,340.,66.,true);
}

fn stations(a:&App,c:&mut Canvas,f:&Typography) {
    button(c,f,"Field notes · offline",10.,87.,340.,58.,a.station==0);
    for (i,(code,city)) in STATIONS.iter().enumerate().skip(1) {
        let x=94.+172.*((i-1)%2) as f32;
        let y=175.+73.*((i-1)/2) as f32;
        let on=i==a.station;
        card(c,x-83.,y,166.,67.,if on {SEA} else {LIGHT});
        mid(c,f,city,x,y+10.,if on {CREAM} else {INK});
        small(c,f,code,x,y+37.,if on {CLOUD} else {GREY});
    }
    small(c,f,"Select a source to see its local history.",180.,641.,GREY);
    small(c,f,"Sync sends the station code to NOAA.",180.,668.,GREY);
}

fn history(a:&App,c:&mut Canvas,f:&Typography) {
    let t=a.local(a.now);
    small(c,f,&format!("{}  ·  {}  ·  hPa",STATIONS[a.station].1,t.offset.name),180.,91.,GREY);
    if a.log.rows.is_empty(){mid(c,f,"No entries yet",180.,317.,GREY);}
    for (i,r) in a.log.rows.iter().rev().skip(a.offset).take(8).enumerate() {
        let y=126.+63.*i as f32;
        let t=a.local(r.at);
        card(c,10.,y,340.,58.,LIGHT);
        mid(c,f,&format!("{:.1}",r.pressure as f32/10.),59.,y+19.,INK);
        f.label(c,fp::t().caption,&format!("{}   {} {}",t.date(),t.time(),t.offset.name),107.,y+8.,INK);
        f.label(c,fp::t().caption,&format!("{}  ·  Wind {}",SKIES[r.sky],WIND[r.wind]),107.,y+31.,GREY);
    }
    if a.offset>0 {button(c,f,"Newer",10.,642.,166.,57.,false);}
    if a.offset+8<a.log.rows.len() {button(c,f,"Older",182.,642.,166.,57.,false);}
}

pub fn draw(a:&App,c:&mut Canvas,f:&Typography) {
    c.fill(Rect::new(0,0,720,1600),PAPER);
    let (title,tip)=match a.page {
        Screen::Trend=>("Weather Log","Zambretti estimate · check official alerts"),
        Screen::Entry=>("Field entry","Your observations stay on this device"),
        Screen::History=>("History","Newest readings appear first"),
        Screen::Stations=>("Source","Field notes and stations stay separate"),
    };
    if a.page==Screen::Trend {
        crate::help::header_ink(c,f,title,crate::SUBTITLE,INK,GREY);
        mid(c,f,"Source",43.,35.,INK);
        mid(c,f,"History",274.,35.,INK);
    } else {
        st::name(c,f,title,st::NAME_TOP);
        mid(c,f,"Back",43.,49.,INK);
    }
    match a.page {
        Screen::Trend=>trend(a,c,f),
        Screen::Entry=>edit(a,c,f),
        Screen::Stations=>stations(a,c,f),
        Screen::History=>history(a,c,f),
    }
    small(c,f,&f.fit(fp::t().caption,if a.message.is_empty(){tip}else{a.message},336.),180.,718.,GREY);
    fp::home_indicator(c);
}
