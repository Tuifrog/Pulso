
#[test]
#[ignore="requires PULSO_SAMPLES"]
fn containers(){
unsafe{
    let dir=PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
    let hwnd=CreateWindowExW(0,w!("STATIC"),w!("Pulso test"),WS_POPUP,0,0,640,360,null_mut(),null_mut(),null_mut(),std::ptr::null());
    assert!(!hwnd.is_null());
    let mut engine=Engine::new(0,hwnd as usize);
    engine.send(Command::Volume(0));
    let mut count=0;
    for (i,name) in ["disco/BDMV/STREAM/00001.m2ts","disco/BDMV/STREAM/00002.m2ts","sample.mkv","sample.mov","sample.m4v","sample.avi","sample.wmv","sample.ts","sample.webm"].iter().enumerate(){
        let id=i as u64+1;
        eprintln!("Testing {name}");
        engine.send(Command::Load(id,dir.join(name.replace('/',"\\")),0,None,true));
        let now=Instant::now();let mut video=false;
        'file:while now.elapsed().as_secs()<6{
            let mut msg=MSG::default();
            while PeekMessageW(&mut msg,null_mut(),0,0,PM_REMOVE)!=0{TranslateMessage(&msg);DispatchMessageW(&msg);}
            while let Ok((n,e))=engine.rx.try_recv(){
                if n!=id{continue}
                eprintln!("{name} {e:?}");
                match e{
                    Event::Error(_)=>break 'file,
                    Event::Ready(_,v)=>video=v,
                    Event::Time(t) if video&&t>=240=>{count+=1;break 'file}
                    _=>()
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
    }
    engine.shutdown();DestroyWindow(hwnd);assert_eq!(count,9);
}}

#[test]
#[ignore="requires PULSO_SAMPLES"]
fn bluray_continuous_playback(){
    unsafe{
        let dir=PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap()).join("disco");
        let f=crate::disc::main_feature(&dir).unwrap();
        let h=CreateWindowExW(0,w!("STATIC"),w!("Teste BDMV"),WS_POPUP,0,0,640,360,null_mut(),null_mut(),null_mut(),std::ptr::null());
        let mut engine=Engine::new(0,h as usize);
        engine.send(Command::Volume(0));engine.send(Command::Load(50,f,0,None,true));
        let now=Instant::now();let mut segments=0;let mut done=false;let mut has_second=false;
        while now.elapsed().as_secs()<19&&!done{
            let mut msg=MSG::default();
            while PeekMessageW(&mut msg,null_mut(),0,0,PM_REMOVE)!=0{TranslateMessage(&msg);DispatchMessageW(&msg);}
            while let Ok((_,e))=engine.rx.try_recv(){
                eprintln!("BDMV {e:?}");
                match e{
                    Event::Error(msg)=>panic!("{msg}"),
                    Event::Ready(d,v)=>{assert_eq!(d,9000);assert!(v);segments+=1}
                    Event::Time(t) if t>5350=>has_second=true,
                    Event::End=>done=true,
                    _=>()
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
        engine.shutdown();DestroyWindow(h);
        assert!(crate::ac3::OUTPUT.load(std::sync::atomic::Ordering::Relaxed)>48000,"PCM output missing");assert_eq!(segments,2);assert!(done&&has_second)
    }
}
#[test]
#[ignore="requires PULSO_SAMPLES"]
fn library_with_images(){
    use windows_sys::Win32::{Foundation::RECT,Graphics::Gdi::*};
    use super::{App,create,Action};
    unsafe{
        let dir=PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
        let (h,child)=create();let mut a=App::new(h,child,PathBuf::from("target/isolated-art-test.dat"));
        let paths=["tagged.mp3","Música test.mp3","amostra.mp4","sample.mkv","sample.mov","sample.wmv","sample.avi","sample.webm","vp9opus.webm","disco\\BDMV\\PLAYLIST\\00001.mpls"];
        a.lib.insert(paths.iter().map(|n|{let p=dir.join(n);let info=crate::tags::metadata(&p);(p,info)}).collect());
        a.lib.make_queue(0);a.lib.order=[5,1];a.lib.filter();a.duration=16463;
        let (w,hgt)=(a.w,a.h);
        let screen=GetDC(null_mut());let dc=CreateCompatibleDC(screen);
        let mut info=BITMAPINFO::default();
        info.bmiHeader.biSize=40;info.bmiHeader.biWidth=w;info.bmiHeader.biHeight=hgt;info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;
        let mut data=null_mut();let bmp=CreateDIBSection(screen,&info,DIB_RGB_COLORS,&mut data,null_mut(),0);
        assert!(!bmp.is_null());let old=SelectObject(dc,bmp);
        let now=Instant::now();
        loop{
            a.art.receive();
            let list=a.lib.visible.iter().map(|&n|&a.lib.tracks[n]);
            a.art.schedule(Some(&a.lib.tracks[0]),list);
            if a.art.get(&a.lib.tracks[0],true).is_some()&&a.art.get(&a.lib.tracks[0],false).is_some()&&!a.lib.video{a.act(Action::Tab(true))}
            if a.lib.video&&a.art.get(&a.lib.tracks[2],false).is_some(){break}
            assert!(now.elapsed().as_secs()<12);thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(a.hit(w-80,190),Action::Sort);
        super::paint::draw(&a,dc,RECT{left:0,top:0,right:w,bottom:hgt});
        GdiFlush();
        let len=(w*hgt*4)as usize;
        let mut file=b"BM".to_vec();
        for n in [len as u32+54,0,54,40,w as u32,hgt as u32,0x200001,0,len as u32,0,0,0,0]{file.extend(n.to_le_bytes())}
        file.extend_from_slice(std::slice::from_raw_parts(data as *const u8,len));
        std::fs::write("target/covers.bmp",file).unwrap();
        SelectObject(dc,old);DeleteObject(bmp);DeleteDC(dc);ReleaseDC(null_mut(),screen);
        a.engine.shutdown();DestroyWindow(h);
    }
}
