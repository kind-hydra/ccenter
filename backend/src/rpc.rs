use crate::{crypto, log, chat::Chat, captcha::Captcha};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use sodiumoxide::crypto::box_;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response, Server};
struct State { sk: box_::SecretKey, origin: String, seen: Mutex<HashMap<String,i64>>, pow: Mutex<HashMap<String,(i64,u32)>>, tokens: Mutex<HashMap<String,i64>>, rate: Mutex<HashMap<String,(f64,i64)>>, tok_rate: Mutex<HashMap<String,(f64,i64)>>, reg_rate: Mutex<HashMap<String,(u32,i64)>>, captcha: Arc<Captcha>, chat: Arc<Chat> }
fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
fn hdr(k:&[u8],v:&[u8])->Header{Header::from_bytes(k,v).unwrap()}
fn header(req:&tiny_http::Request,name:&str)->String{for h in req.headers(){if h.field.as_str().as_str().eq_ignore_ascii_case(name){return h.value.as_str().to_string();}}String::new()}
fn client_ip(req:&tiny_http::Request)->String{let cf=header(req,"CF-Connecting-IP");if !cf.is_empty(){return cf;}let xf=header(req,"X-Forwarded-For");if !xf.is_empty(){return xf.split(',').next().unwrap_or("").trim().to_string();}"unknown".to_string()}
fn cors(o:&str)->Vec<Header>{vec![hdr(b"Access-Control-Allow-Origin",o.as_bytes()),hdr(b"Access-Control-Allow-Methods",b"GET, POST, OPTIONS"),hdr(b"Access-Control-Allow-Headers",b"Content-Type")]}
fn respond(req:tiny_http::Request,code:u16,body:String,o:&str){let mut r=Response::from_string(body).with_status_code(code).with_header(hdr(b"Content-Type",b"application/json")).with_header(hdr(b"Cache-Control",b"no-store"));for h in cors(o){r=r.with_header(h);}let _=req.respond(r);}
fn respond_media(req:tiny_http::Request,mime:&str,bytes:Vec<u8>,o:&str){let disp=if mime=="application/octet-stream"{"attachment"}else{"inline"};let mut r=Response::from_data(bytes).with_status_code(200).with_header(hdr(b"Content-Type",mime.as_bytes())).with_header(hdr(b"X-Content-Type-Options",b"nosniff")).with_header(hdr(b"Content-Disposition",disp.as_bytes())).with_header(hdr(b"Cache-Control",b"public, max-age=31536000"));for h in cors(o){r=r.with_header(h);}let _=req.respond(r);}
pub fn serve(listener:std::net::TcpListener,origin:String,sk:box_::SecretKey)->Result<()>{let server=Server::from_listener(listener,None).map_err(|e|anyhow::anyhow!("server: {e}"))?;log::log("rpc","listening on http://127.0.0.1 (inherited socket if reloading)");let chat=Arc::new(Chat::new());{let c=chat.clone();std::thread::spawn(move||loop{c.flush();std::thread::sleep(std::time::Duration::from_millis(200));});}let st=Arc::new(State{sk,origin,seen:Mutex::new(HashMap::new()),pow:Mutex::new(HashMap::new()),tokens:Mutex::new(HashMap::new()),rate:Mutex::new(HashMap::new()),tok_rate:Mutex::new(HashMap::new()),reg_rate:Mutex::new(HashMap::new()),captcha:Arc::new(Captcha::new()),chat});for req in server.incoming_requests(){let s=st.clone();std::thread::spawn(move||handle(req,s));}Ok(())}
fn handle(mut req:tiny_http::Request,st:Arc<State>){
    let ip=client_ip(&req);let url=req.url().to_string();let path=url.split('?').next().unwrap_or("").to_string();
    match req.method(){
        Method::Options=>{let mut r=Response::empty(204);for h in cors(&st.origin){r=r.with_header(h);}let _=req.respond(r);return;}
        Method::Get if path=="/health"=>{respond(req,200,"{\"ok\":true}".into(),&st.origin);return;}
        Method::Get if path=="/pubkey"=>{respond(req,200,json!({"pub":B64.encode(st.sk.public_key().as_ref())}).to_string(),&st.origin);return;}
        Method::Get if path=="/captcha"=>{let (id,img)=st.captcha.issue();respond(req,200,json!({"id":id,"img":B64.encode(img)}).to_string(),&st.origin);return;}
        Method::Get if path=="/challenge"=>{let ch=crypto::rand_hex16();st.pow.lock().unwrap().insert(ch.clone(),(now_ms(),16));respond(req,200,json!({"challenge":ch,"difficulty":16}).to_string(),&st.origin);return;}
        Method::Get if path=="/messages"=>{let since=url.split("since=").nth(1).and_then(|s|s.parse::<u64>().ok()).unwrap_or(0);respond(req,200,Value::Array(st.chat.since(since)).to_string(),&st.origin);return;}
        Method::Get if path.starts_with("/media/")=>{match st.chat.get_media(&path[7..]){Some((mime,bytes))=>respond_media(req,&mime,bytes,&st.origin),None=>respond(req,404,"{}".into(),&st.origin)}return;}
        Method::Post if path=="/pow"=>{let mut b=String::new();let _=req.as_reader().take(4096).read_to_string(&mut b);let v:Value=serde_json::from_str(&b).unwrap_or(Value::Null);let ch=v["challenge"].as_str().unwrap_or("");let nonce=v["nonce"].as_u64().unwrap_or(0);let ok={let mut p=st.pow.lock().unwrap();match p.get(ch).map(|(t,d)|(*t,*d)){Some((t,d)) if now_ms()-t<120_000=>{p.remove(ch);crypto::lz_bits(&crypto::pow_hash(ch,nonce))>=d},_=>false}};if !ok{respond(req,403,"{}".into(),&st.origin);return;}let tok=crypto::rand_hex16();st.tokens.lock().unwrap().insert(tok.clone(),now_ms()+3_600_000);respond(req,200,json!({"token":tok}).to_string(),&st.origin);return;}
        Method::Post if path=="/attest"=>{let mut b=String::new();let _=req.as_reader().take(65536).read_to_string(&mut b);let v:Value=serde_json::from_str(&b).unwrap_or(Value::Null);log::log("attest",&format!("ip={ip} fp={} score={} hard={}",v["fp"].as_str().unwrap_or("?"),v["score"],v["hard"]));respond(req,200,"{}".into(),&st.origin);return;}
        Method::Post if path=="/register"||path=="/send"||path=="/upload"||path=="/rpc"=>{}
        _=>{respond(req,404,"{}".into(),&st.origin);return;}
    }
    let mut body=String::new();
    if req.as_reader().take(4_000_000).read_to_string(&mut body).is_err(){respond(req,400,"{}".into(),&st.origin);return;}
    let wire:Value=match serde_json::from_str(&body){Ok(v)=>v,Err(_)=>{respond(req,400,"{}".into(),&st.origin);return;}};
    let (e,n,c)=(wire["e"].as_str().unwrap_or(""),wire["n"].as_str().unwrap_or(""),wire["c"].as_str().unwrap_or(""));
    let tok=wire["tok"].as_str().unwrap_or("");
    let tok_ok={let t=st.tokens.lock().unwrap();match t.get(tok){Some(exp) if *exp>now_ms()=>true,_=>false}};
    if !tok_ok{let allow={let mut r=st.rate.lock().unwrap();let en=r.entry(ip.clone()).or_insert((20.0,now_ms()));let now=now_ms();en.0=(en.0+(now-en.1) as f64*0.01).min(20.0);en.1=now;if en.0>=1.0{en.0-=1.0;true}else{false}};if !allow{respond(req,429,"{}".into(),&st.origin);return;}respond(req,403,"{}".into(),&st.origin);return;}
    { let mut tr=st.tok_rate.lock().unwrap(); let now=now_ms(); let en=tr.entry(tok.to_string()).or_insert((20.0,now)); en.0=(en.0+(now-en.1) as f64*0.01).min(20.0); en.1=now; if en.0<1.0{respond(req,429,"{}".into(),&st.origin);return;} en.0-=1.0; }
    { let mut seen=st.seen.lock().unwrap(); let now=now_ms(); seen.retain(|_,exp| *exp>now); if seen.contains_key(n){log::log("rpc",&format!("replay ip={ip}"));respond(req,403,"{\"error\":\"security\"}".into(),&st.origin);return;} seen.insert(n.to_string(),now+120_000); }
    let plain=match crypto::open_wire(&st.sk,e,n,c){Ok(p)=>p,Err(_)=>{log::log("rpc",&format!("bad-mac ip={ip}"));respond(req,403,"{\"error\":\"security\"}".into(),&st.origin);return;}};
    let m:Value=match serde_json::from_slice(&plain){Ok(v)=>v,Err(_)=>{respond(req,400,"{}".into(),&st.origin);return;}};
    if path=="/register" { let rr=st.reg_rate.lock().unwrap(); let now=now_ms(); if let Some((cnt,start))=rr.get(&ip){ if now-start<600_000 && *cnt>=5 { drop(rr); log::log("rpc",&format!("reg-limit ip={ip}")); respond(req,429,"{\"error\":\"rate\"}".into(),&st.origin); return; } } }
    let mut reply:Value=match path.as_str(){
        "/register"=>{if !st.captcha.verify(m["cid"].as_str().unwrap_or(""),m["capt"].as_str().unwrap_or("")){json!({"ok":false,"error":"captcha"})}else{match st.chat.register(m["user"].as_str().unwrap_or(""),m["token"].as_str().unwrap_or("")){Ok(())=>{let mut rr=st.reg_rate.lock().unwrap();let now=now_ms();let en=rr.entry(ip.clone()).or_insert((0,now));if now-en.1>=600_000{*en=(0,now);}en.0+=1;json!({"ok":true})},Err(e)=>json!({"ok":false,"error":e})}}},
        "/send"=>{let u=m["user"].as_str().unwrap_or("");if !st.chat.verify(u,m["token"].as_str().unwrap_or("")){json!({"ok":false,"error":"auth"})}else{st.chat.enqueue(u,m["text"].as_str().unwrap_or(""),m["media"].as_str().unwrap_or(""),m["kind"].as_str().unwrap_or("text"));json!({"ok":true})}},
        "/upload"=>{let u=m["user"].as_str().unwrap_or("");if !st.chat.verify(u,m["token"].as_str().unwrap_or("")){json!({"ok":false,"error":"auth"})}else{let data=B64.decode(m["data"].as_str().unwrap_or("")).unwrap_or_default();if data.len()>2_000_000{json!({"ok":false,"error":"too large"})}else{json!({"ok":true,"media":st.chat.store_media(m["mime"].as_str().unwrap_or("application/octet-stream"),data)})}}},
        _=>json!({"rid":n,"data":{"i":m["i"],"serverTs":now_ms()}}),
    };
    reply["rid"]=json!(n);
    match crypto::seal_reply(&st.sk,e,&serde_json::to_vec(&reply).unwrap()){Ok((n2,c2))=>respond(req,200,json!({"n":n2,"c":c2}).to_string(),&st.origin),Err(_)=>respond(req,400,"{}".into(),&st.origin)}
}
