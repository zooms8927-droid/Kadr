use std::{io::{self, BufRead},thread,time::{Duration,Instant},sync::mpsc};
type Handle=usize;
#[repr(C)]
struct Value { status:u32, number:f64 }
#[repr(C)]
struct Item { name:*const u16, value:Value }

extern "system" {
    fn PdhOpenQueryW(src:*const u16,user:usize,q:*mut Handle)->u32;
    fn PdhAddEnglishCounterW(q:Handle,path:*const u16,user:usize,c:*mut Handle)->u32;
    fn PdhCollectQueryData(q:Handle)->u32;
    fn PdhGetFormattedCounterArrayW(c:Handle,fmt:u32,size:*mut u32,count:*mut u32,buf:*mut Item)->u32;
    fn PdhCloseQuery(q:Handle)->u32;
}
fn query() -> Option<(Handle,Handle)> {
    let (mut q,mut c)=(0,0);
    let path:Vec<_>=r"\PhysicalDisk(*)\% Idle Time".encode_utf16().chain([0]).collect();
    unsafe {
        if PdhOpenQueryW(std::ptr::null(),0,&mut q)!=0{return None}
        if PdhAddEnglishCounterW(q,path.as_ptr(),0,&mut c)!=0 {
            PdhCloseQuery(q);return None
        }
        PdhCollectQueryData(q);
    }
    Some((q,c))
}
// PDH returns an array followed by the UTF-16 instance names in the same buffer.
fn busiest((q,c):(Handle,Handle))->Option<i32>{
    let mut buf=vec![0u64;8192];
    let mut bytes=(buf.len()*8) as u32;
    let mut count=0;
    let p=buf.as_mut_ptr().cast::<Item>();
    unsafe {
        if PdhCollectQueryData(q)!=0 ||
           PdhGetFormattedCounterArrayW(c,0x200,&mut bytes,&mut count,p)!=0 ||
           count as usize>buf.len()*8/std::mem::size_of::<Item>() {return None}
        std::slice::from_raw_parts(p,count as usize).iter()
          .filter(|i|i.value.status<=1 && i.value.number.is_finite() &&
              !i.name.is_null() && (48..=57).contains(&*i.name))
          .map(|i|(100.0-i.value.number).round().clamp(0.,100.) as i32).max()
    }
}
// Output is the maximum block in KiB and minimum interval in milliseconds.
fn budget(busy:i32,playing:bool,stall:bool)->(u32,u32){
    match (playing,stall,busy) {
        (true,true,_) | (true,_,85..)=> (128,750),
        (true,_,60..)=> (256,500),
        (true,_,_)=> (512,250),
        (false,_,85..)=> (512,200),
        (false,_,60..)=> (1024,120),
        _=> (2048,85)
    }
}
// OPFS remains browser-owned. Delay cleanup when the disk is busy.
fn cleanup_delay(busy:i32,playing:bool)->u32 {
    if playing {return 0}
    match busy {85.. =>1500,60.. =>600,-1=>300,_=>100}
}
fn main(){
    let query=query();
    let (tx,rx)=mpsc::channel();
    thread::spawn(move||{
        for line in io::stdin().lock().lines().map_while(Result::ok){
            if tx.send(line).is_err(){break}
        }
    });
    let mut playing=false;
    let mut stressed_until=Instant::now();
    loop {
        thread::sleep(Duration::from_millis(500));
        loop {
            match rx.try_recv(){
                Ok(s)=>match s.as_str(){
                    "play"=>{playing=true;stressed_until=Instant::now()+Duration::from_secs(8)},
                    "stop"=>playing=false,
                    "stall"=>stressed_until=stressed_until.max(Instant::now()+Duration::from_secs(3)),
                    _=>{}
                },
                Err(mpsc::TryRecvError::Disconnected)=>return,
                Err(mpsc::TryRecvError::Empty)=>break
            }
        }
        let busy=query.and_then(busiest).unwrap_or(-1);
        let (size,delay)=budget(busy,playing,Instant::now()<stressed_until);
        println!("{busy} {size} {delay} {}",cleanup_delay(busy,playing));
    }
}
#[test]
fn limits(){
    assert_eq!(cleanup_delay(95,false),1500);
    assert_eq!(cleanup_delay(20,true),0);
    assert_eq!(budget(100,true,false),(128,750));
    assert_eq!(budget(40,true,true),(128,750));
    assert_eq!(budget(-1,true,false),(512,250));
    assert_eq!(budget(70,false,false),(1024,120));
}

