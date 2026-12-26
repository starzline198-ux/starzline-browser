using System;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;
using Starzline.Engine;

namespace Starzline.Ai
{
    /// <summary>
    /// Orb's eyes and hands on a page: its visible cursor, real mouse and keyboard input, reading, and pulling out data.
    /// Everything runs in an isolated world, so the page can't see, change or imitate it.
    /// </summary>
    static class PageHands
    {
        static async Task<JToken> CdpAsync(BrowserTab t, string method, JObject args) => JObject.Parse(await t.Core.CallDevToolsProtocolMethodAsync(method, args.ToString(Newtonsoft.Json.Formatting.None)));

        /// <summary>Carries on as soon as the page is calm, instead of waiting a fixed time.</summary>
        public static async Task SettleAsync(BrowserTab t, CancellationToken stop, int grace = 120)
        {
            await Task.Delay(grace, stop); var until = DateTime.UtcNow.AddSeconds(12);
            while (t.Core == null && DateTime.UtcNow < until) await Task.Delay(40, stop);
            while (DateTime.UtcNow < until)
            {
                stop.ThrowIfCancellationRequested();
                try
                {
                    // ready once the page has been parsed and its content has stopped changing for a moment; slow images and ads aren't waited for
                    var ok = await t.EvalIsolatedAsync("new Promise(r=>{if(document.readyState==='loading'||!document.body)return r(false);let q;const m=new MutationObserver(()=>{clearTimeout(q);q=setTimeout(done,140)}),done=()=>{m.disconnect();clearTimeout(c);r(true)},c=setTimeout(done,1100);m.observe(document.body,{childList:true,subtree:true});q=setTimeout(done,140)})", 2500);
                    if (ok != null && ok.Type == JTokenType.Boolean && (bool)ok) return;
                }
                catch (Exception ex) when (!(ex is OperationCanceledException)) { } // the page was replaced while we looked; look again
                await Task.Delay(60, stop);
            }
        }

        public static async Task<JToken> ReadAsync(BrowserTab t) { await EnsureAsync(t); return await t.EvalIsolatedAsync("__sz.read()", 8000); }
        public static async Task<JToken> LocateAsync(BrowserTab t, int n)
        {
            await EnsureAsync(t); var e = await t.EvalIsolatedAsync("__sz.locate(" + n + ")");
            if (e == null || e.Type == JTokenType.Null) throw new InvalidOperationException("Element " + n + " is gone. Read the page again."); return e;
        }
        static async Task EnsureAsync(BrowserTab t) => await t.EvalIsolatedAsync("globalThis.__sz||(" + Script + ")");

        /// <summary>Glides the cursor to a point. The page shows where Orb is about to act before it acts.</summary>
        public static async Task GlideAsync(BrowserTab t, JToken e) => await t.EvalIsolatedAsync("__sz.glide(" + Num(e["x"]) + "," + Num(e["y"]) + ")");
        static string Num(JToken v) => ((double)v).ToString("0.##", System.Globalization.CultureInfo.InvariantCulture);
        public static async Task ShowAsync(BrowserTab t, bool on) { try { if (t?.Core == null || !Core.Omnibox.IsWebUrl(t.Url)) return; await EnsureAsync(t); await t.EvalIsolatedAsync(on ? "__sz.on()" : "__sz.off()", 1500); } catch (Exception ex) when (!(ex is OperationCanceledException)) { } }

        public static async Task ClickAsync(BrowserTab t, int n)
        {
            var e = await LocateAsync(t, n); await GlideAsync(t, e); e = await LocateAsync(t, n); await t.EvalIsolatedAsync("__sz.press()");
            if (!(bool)e["hit"]) { await t.EvalIsolatedAsync("__sz.refs[" + n + "].click()"); return; } // covered by something, such as a cookie banner
            JObject M(string type, string button, int clicks) => new JObject { ["type"] = type, ["x"] = e["x"], ["y"] = e["y"], ["button"] = button, ["clickCount"] = clicks };
            await CdpAsync(t, "Input.dispatchMouseEvent", M("mouseMoved", "none", 0)); await CdpAsync(t, "Input.dispatchMouseEvent", M("mousePressed", "left", 1)); await CdpAsync(t, "Input.dispatchMouseEvent", M("mouseReleased", "left", 1));
        }

        public static async Task TypeAsync(BrowserTab t, int n, string text)
        {
            var e = await LocateAsync(t, n); await GlideAsync(t, e); await t.EvalIsolatedAsync("__sz.press();__sz.focus(" + n + ")");
            if (text == "") { await KeyAsync(t, "Backspace", 8, null); return; }
            // a few pieces, so it reads as typing without costing real time
            var piece = Math.Max(1, (int)Math.Ceiling(text.Length / 14.0));
            for (var i = 0; i < text.Length;) { var len = Math.Min(piece, text.Length - i); if (i + len < text.Length && char.IsHighSurrogate(text[i + len - 1])) len++; await CdpAsync(t, "Input.insertText", new JObject { ["text"] = text.Substring(i, len) }); i += len; if (i < text.Length) await Task.Delay(14); }
        }
        public static async Task KeyAsync(BrowserTab t, string key, int code, string text)
        {
            var d = new JObject { ["type"] = "keyDown", ["key"] = key, ["code"] = key, ["windowsVirtualKeyCode"] = code }; if (text != null) d["text"] = text; await CdpAsync(t, "Input.dispatchKeyEvent", d); d["type"] = "keyUp"; d.Remove("text"); await CdpAsync(t, "Input.dispatchKeyEvent", d);
        }

        const string Script = @"(()=>{
const S=globalThis.__sz={refs:[]},clean=(s,n)=>(s||'').replace(/\s+/g,' ').trim().slice(0,n);
const label=S.label=e=>clean(e.getAttribute('aria-label')||(e.labels&&e.labels[0]&&e.labels[0].innerText)||e.innerText||e.placeholder||e.title||(/^(submit|button)$/.test(e.type)?e.value:'')||e.name||(e.querySelector('img[alt]')||{}).alt||e.tagName.toLowerCase(),90);
const seen=e=>{const r=e.getBoundingClientRect();if(r.width<2||r.height<2)return false;const s=getComputedStyle(e);return s.visibility!=='hidden'&&s.display!=='none'&&+s.opacity>.05};
const PICK='a[href],button,input:not([type=hidden]),textarea,select,[role=button],[role=link],[role=tab],[role=menuitem],[role=option],[role=checkbox],[role=switch],[contenteditable=true],summary';
S.read=()=>{S.refs=[];const out=[],links=[],vis=[],rest=[];for(const e of document.querySelectorAll(PICK)){if(e.closest('[data-starzline]')||!seen(e))continue;const r=e.getBoundingClientRect();(r.bottom>0&&r.top<innerHeight?vis:rest).push(e)}
 for(const e of vis.concat(rest)){if(S.refs.length>=240)break;const n=S.refs.push(e)-1,t=e.tagName,k=t==='A'?'link':t==='INPUT'?/^(button|submit)$/.test(e.type)?'button':(e.type||'text')+' field':t==='TEXTAREA'||e.isContentEditable?'text field':t==='SELECT'?'choice':'button';let v='';
  if(t==='INPUT'&&/^(text|search|email|url|number|tel|date)?$/.test(e.type)&&e.value)v=' = '+clean(e.value,60);if(/^(checkbox|radio)$/.test(e.type))v=e.checked?' (on)':' (off)';if(t==='SELECT')v=' = '+clean((e.selectedOptions[0]||{}).text,40)+' of: '+[...e.options].slice(0,12).map(o=>clean(o.text,30)).join(' | ');
  out.push('['+n+'] '+k+': '+label(e)+v);if(t==='A'&&/^https?:/.test(e.href))links.push(e.href)}
 return{text:(document.body?document.body.innerText:'').replace(/[ \t]+\n/g,'\n').replace(/\n{3,}/g,'\n\n').slice(0,15000),items:out.join('\n'),links,scroll:Math.round(scrollY/Math.max(1,document.documentElement.scrollHeight-innerHeight)*100)||0}};
S.locate=n=>{const e=S.refs[n];if(!e||!e.isConnected)return null;let r=e.getBoundingClientRect();if(r.top<70||r.bottom>innerHeight-50){e.scrollIntoView({block:'center',behavior:'instant'});r=e.getBoundingClientRect()}const x=Math.max(1,Math.min(innerWidth-2,r.x+r.width/2)),y=Math.max(1,Math.min(innerHeight-2,r.y+r.height/2)),h=document.elementFromPoint(x,y),l=label(e),f=e.form,ty=(e.type||'').toLowerCase(),id=(e.autocomplete||'')+' '+(e.name||'')+' '+(e.id||'')+' '+l;
 return{x,y,hit:!!h&&(e.contains(h)||h.contains(e)),label:l,choice:e.tagName==='SELECT',editable:e.isContentEditable||e.tagName==='TEXTAREA'||e.tagName==='INPUT'&&!/^(button|submit|checkbox|radio|file|image|reset|range|color)$/.test(ty),
 secret:ty==='password'||/\bcc-|card.?(num|no\b)|\bcvc|\bcvv|security.?code|one-time-code|\botp\b|\bssn\b|\biban\b/i.test(id),
 serious:(ty==='submit'||e.tagName==='BUTTON'&&ty==='submit')&&!!f&&!/search|find/i.test((f.action||'')+(f.getAttribute('role')||'')+l)||/\b(buy|pay|order|purchase|checkout|check out|subscribe|donate|transfer|send|post|publish|share|delete|remove|cancel|confirm|submit|agree|accept|sign|log ?in|register|create account|book|reserve|apply|authori[sz]e|allow|install|download)\b/i.test(l)}};
S.focus=n=>{const e=S.refs[n];e.focus();if(e.select)e.select();else{const g=getSelection();g.selectAllChildren(e)}return 1};
S.choose=(n,v)=>{const e=S.refs[n],o=[...e.options].find(o=>o.text.trim().toLowerCase()===v.toLowerCase())||[...e.options].find(o=>o.text.toLowerCase().includes(v.toLowerCase()));if(!o)return null;e.value=o.value;e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));return o.text};

// the cursor and the glow: in a closed shadow root, so page styles can't touch them and clicks pass straight through
let host,cur,cx=innerWidth*.6,cy=innerHeight*.45;const calm=matchMedia('(prefers-reduced-motion:reduce)').matches;
S.on=()=>{if(host&&host.isConnected)return;host=document.createElement('div');host.setAttribute('data-starzline','');host.style.cssText='all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none';const r=host.attachShadow({mode:'closed'}),s=new CSSStyleSheet;
 s.replaceSync(`.g{position:fixed;inset:0;box-shadow:inset 0 0 0 3px #F2C85B,inset 0 0 42px rgb(242 200 91/.38);opacity:0;animation:i .3s forwards}@keyframes i{to{opacity:1}}.c{position:fixed;left:0;top:0;width:30px;height:30px;margin:-4px 0 0 -4px;filter:drop-shadow(0 2px 5px rgb(10 16 36/.55));will-change:transform}.c svg{display:block;overflow:visible;transition:transform .09s}.c.p svg{transform:scale(.78)}.r{position:fixed;width:12px;height:12px;margin:-6px 0 0 -6px;border-radius:50%;border:2.5px solid #F2C85B;animation:r .5s ease-out forwards}@keyframes r{to{transform:scale(4.4);opacity:0}}`);r.adoptedStyleSheets=[s];
 const g=document.createElement('div');g.className='g';cur=document.createElement('div');cur.className='c';const N='http://www.w3.org/2000/svg',v=document.createElementNS(N,'svg'),p=document.createElementNS(N,'path');v.setAttribute('viewBox','0 0 30 30');v.setAttribute('width',30);v.setAttribute('height',30);p.setAttribute('d','M4 4 L25 12.4 C19.6 13.4 17 15.6 15.6 18 C14.4 20.2 13.6 22.4 12.6 25.6 Z');p.setAttribute('fill','#F2C85B');p.setAttribute('stroke','#1D2742');p.setAttribute('stroke-width','2');p.setAttribute('stroke-linejoin','round');v.append(p);const el=(n,a)=>{const e=document.createElementNS(N,n);for(const k in a)e.setAttribute(k,a[k]);v.append(e)};el('circle',{cx:27,cy:27,r:8.5,fill:'#F2C85B',stroke:'#1D2742','stroke-width':2});el('ellipse',{cx:24,cy:23.6,rx:3.4,ry:2,fill:'#fff',opacity:.6});el('rect',{x:23.6,y:24.4,width:2.3,height:5,rx:1.15,fill:'#171D33'});el('rect',{x:28.1,y:24.4,width:2.3,height:5,rx:1.15,fill:'#171D33'});cur.append(v);r.append(g,cur);S.root=r;document.documentElement.append(host);cur.style.transform=`translate(${cx}px,${cy}px)`};
S.off=()=>{if(host)host.remove();host=null};
S.glide=async(x,y)=>{S.on();const d=Math.hypot(x-cx,y-cy),ms=calm?0:Math.min(300,110+d*.22),a=cur.animate([{transform:`translate(${cx}px,${cy}px)`},{transform:`translate(${x}px,${y}px)`}],{duration:ms,easing:'cubic-bezier(.3,.05,.2,1)',fill:'forwards'});cx=x;cy=y;await Promise.race([a.finished,new Promise(r=>setTimeout(r,ms+60))]);cur.style.transform=`translate(${x}px,${y}px)`;a.cancel();return 1};
S.press=()=>{if(!cur)return 1;cur.classList.add('p');setTimeout(()=>cur&&cur.classList.remove('p'),130);const o=document.createElement('div');o.className='r';o.style.left=cx+'px';o.style.top=cy+'px';S.root.append(o);setTimeout(()=>o.remove(),520);return 1};

// data: every real table, then every run of look-alike blocks (search results, product cards, listings)
S.sets=()=>{const sets=[],txt=(e,n)=>clean(e.innerText||e.textContent,n||400);
 for(const t of document.querySelectorAll('table')){if(!seen(t)||t.querySelector('table'))continue;const rows=[...t.rows].map(r=>[...r.cells]);const wide=rows.filter(r=>r.length>1);if(wide.length<2)continue;const hr=rows.find(r=>r.length>1&&r.every(c=>c.tagName==='TH'))||(t.tHead&&t.tHead.rows[0]?[...t.tHead.rows[0].cells]:null),w=Math.max(...wide.map(r=>r.length)),used={},cols=[...Array(w)].map((_,i)=>{let c=hr&&hr[i]?txt(hr[i],60):'';c=c||'Column '+(i+1);if(used[c])c+=' '+ ++used[c];else used[c]=1;return c});
  sets.push({kind:'table',name:t.caption?txt(t.caption,80):'',score:wide.length*w,rows:wide.filter(r=>r!==hr&&!(hr&&r[0]===hr[0])).map(r=>{const o={};cols.forEach((c,i)=>o[c]=r[i]?txt(r[i]):'');const a=r.map(c=>c.querySelector('a[href]')).find(Boolean);if(a)o.Link=a.href;return o})})}
 const taken=new Set;for(const p of document.querySelectorAll('body *')){if(p.children.length<3||p.closest('nav,footer,header,table,select,svg,[data-starzline]')||[...taken].some(q=>q.contains(p)))continue;const by=new Map;for(const c of p.children){const k=c.tagName+'.'+[...c.classList].slice(0,2).join('.');by.has(k)?by.get(k).push(c):by.set(k,[c])}
  for(const g of by.values()){if(g.length<3)continue;const it=g.filter(e=>seen(e)&&txt(e,60).length>7);if(it.length<3)continue;const size=it.reduce((a,e)=>a+txt(e,300).length,0)/it.length,rich=it.filter(e=>e.querySelector('a[href],h1,h2,h3,h4,img')).length/it.length;if(size<18||rich<.6)continue;
   const rows=it.map(e=>{const o={},h=e.querySelector('h1,h2,h3,h4,h5,[class*=title i],[class*=name i]'),a=(h&&(h.closest('a[href]')||h.querySelector('a[href]')))||e.querySelector('a[href]')||(e.matches('a[href]')?e:null),im=e.querySelector('img'),all=txt(e,900);o.Title=clean((h&&(h.getAttribute('title')||h.innerText))||(a&&(a.title||a.innerText))||all,200);
    const pr=e.querySelector('[class*=price i],[itemprop=price]'),m=/(?:[$€£¥₹]|USD|EUR|GBP|AED|SAR|EGP)\s?\d[\d.,]*|\d[\d.,]*\s?(?:[€£$]|USD|EUR|GBP|AED|SAR|EGP)\b/.exec(pr?txt(pr,80)+' '+all:all);if(m)o.Price=m[0];const ra=e.querySelector('[aria-label*=star i],[title*=star i],[class*=rating i]'),rt=ra&&clean(ra.getAttribute('aria-label')||ra.title||ra.innerText,40);if(rt)o.Rating=rt;
    const tm=e.querySelector('time');if(tm)o.Date=clean(tm.dateTime||tm.innerText,40);let rest=all.replace(o.Title,'').trim();if(rest)o.Details=clean(rest,400);if(a&&/^https?:/.test(a.href))o.Link=a.href;if(im&&/^https?:/.test(im.currentSrc||im.src))o.Image=im.currentSrc||im.src;return o});
   taken.add(p);sets.push({kind:'list',name:clean((p.closest('section')||p).querySelector('h1,h2')?.innerText||'',80),score:it.length*Math.min(size,300),rows})}}
 return sets.sort((a,b)=>b.score-a.score).slice(0,6).map(({score,...s})=>s)};
return 1})()";

        // passed as text, which keeps the columns in the page's order
        public static async Task<JArray> DatasetsAsync(BrowserTab t) { await EnsureAsync(t); return JArray.Parse((string)await t.EvalIsolatedAsync("JSON.stringify(__sz.sets())", 10000)); }
        public static async Task<string> ChooseAsync(BrowserTab t, int n, string value) { var e = await LocateAsync(t, n); await GlideAsync(t, e); return (string)await t.EvalIsolatedAsync("__sz.press();__sz.choose(" + n + "," + Newtonsoft.Json.JsonConvert.ToString(value) + ")"); }
    }
}
