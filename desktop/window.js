'use strict';
const el=id=>document.getElementById(id);
const demo=typeof window.ipc?.postMessage!=='function';
document.body.classList.toggle('embedded',demo && window.parent!==window);
const key=new URLSearchParams(location.search).get('demo')||'windows-x64';
const mac=key.startsWith('mac');
const lines=[];
let action='',token=0,previous='',downloaded=0;
function log(s){
  if(!s)return;
  lines.push(s);
  if(lines.length>36)lines.shift();
  const box=el('log');
  box.textContent=lines.join('\n');box.scrollTop=box.scrollHeight;
  el('copy').textContent='复制日志';
}
function showButton(label,next){
  action=next;el('primary').textContent=label;el('primary').disabled=!action;
}
function render(m){
  if(m.newHelper){el('update').hidden=false;return}
  const type=m.state;
  if(m.system)el('system').textContent=m.system;
  if(m.build)el('build').textContent=m.build;
  if(m.channel)el('line').textContent=m.channel;
  if(m.installed!==undefined)el('installed').textContent=m.installed||(type==='busy'?'正在查询':'未检测到');
  if(m.latest!==undefined)el('latest').textContent=m.latest||(type==='busy'?'正在检查':'暂不可用');
  if(type==='busy'||demo&&type==='ready'){
    lines.length=0;
    log('阿布助手 '+el('build').textContent+' · '+el('system').textContent);
  }
  if(m.log)log(m.log);
  if(!type)return;
  const words={
    busy:['正在检查电脑','识别系统与已安装的桌面应用','正在检查…',''],
    ready:[m.installed?'更新 ChatGPT':'安装 ChatGPT 和 Codex','桌面版 · 包含 Codex',m.installed?'确认更新':'一键安装','install'],
    downloading:['正在下载','保持窗口打开，可随时暂停和继续','暂停下载','pause'],
    paused:['已暂停下载','当前窗口保留了进度','继续下载','install'],
    verifying:['校验安装包','核对文件完整性、签名与应用身份','正在校验…',''],
    installing:['正在安装','如果系统请求确认，请核对应用信息','正在安装…',''],
    health:['正在确认应用状态','这可能需要一点时间','正在检查…',''],
    done:['已安装 ChatGPT','使用自己的账号登录后即可开始',demo?'再体验一次':'打开 ChatGPT',demo?'check':'open'],
    error:['暂时无法继续','按提示处理后再试',m.retry?'一键重试':m.installed?'打开已有应用':'重新检查',m.retry?'retry':m.installed?'open':'check']
  };
  if(!words[type])return;
  const [title,lead,label,next]=words[type];
  if(previous!==type||type!=='downloading')log(title+(m.note?' · '+m.note:''));
  previous=type;
  const busy=['busy','downloading','verifying','installing','health'].includes(type);
  el('retry').disabled=busy||type==='paused';el('official').disabled=busy;
  el('activity').hidden=!busy;el('after').hidden=type!=='done';
  el('scenario').hidden=!demo||type!=='ready';
  el('hint').className=type==='error'?'problem':'';
  el('hint').textContent=m.note||'';
  el('title').textContent=title;el('lead').textContent=lead;
  if(type==='error')el('history').open=true;
  showButton(label,next);
  const progress=document.querySelector('progress');
  el('phase').textContent=m.phase||title;el('count').textContent='';
  if(Number.isFinite(m.percent)){progress.value=m.percent;el('count').textContent=m.percent+'%'}
  else progress.removeAttribute('value');
}
window.receive=render;
function send(command){
  if(!demo){
    if(['install','check','retry','open'].includes(command)){showButton('处理中…','');el('retry').disabled=true}
    window.ipc.postMessage(command);return;
  }
  if(['official','credit','guide','contact'].includes(command)){el('hint').textContent='演示中不会打开外部链接。';return}
  const t=++token;
  const later=(fn,ms)=>setTimeout(()=>{if(t===token)fn()},ms);
  if(command==='check'){
    downloaded=0;el('history').open=false;
    render({state:'ready',build:'交互演示',system:(mac?'macOS':'Windows')+(key.endsWith('arm64')?' · ARM64':' · x64'),latest:'ChatGPT 桌面版',installed:'',channel:'仅演示 · 不会下载或安装任何文件',log:'模拟系统、空间和权限检查通过',note:'确认后，将演示下载、校验和安装。'});
  }else if(command==='failure'){
    render({state:'error',retry:true,note:mac?'模拟情况 · 应用正在运行。请退出 ChatGPT 后重试。':'模拟情况 · 0x80073D02，应用被占用。关闭 ChatGPT 后重试。'});
  }else if(command==='pause')render({state:'paused'});
  else if(command==='install'||command==='retry'){
    if(command==='retry'){downloaded=0;log('重新检查通过');el('history').open=false}
    function tick(){
      if(downloaded<100){downloaded+=4;render({state:'downloading',percent:downloaded});later(tick,110)}
      else{render({state:'verifying'});later(()=>render({state:'installing'}),650);later(()=>render({state:'health'}),1450);later(()=>render({state:'done',installed:'ChatGPT 桌面版',note:'演示已完成，电脑没有发生变化。'}),2400)}
    }tick();
  }
}
async function copyField(copy,field){
  const value=field.textContent;
  try{
    if(!navigator.clipboard?.writeText)throw Error();
    await navigator.clipboard.writeText(value);copy.textContent='已复制';
  }catch{
    const sel=window.getSelection();sel.selectAllChildren(field);
    let copied=false;try{copied=document.execCommand('copy')}catch{}
    copy.textContent=copied?'已复制':'请手动复制';
    if(copied)sel.removeAllRanges();
  }
}
el('copy').onclick=()=>copyField(el('copy'),el('log'));
el('copy-qq').onclick=()=>copyField(el('copy-qq'),el('qq'));
el('primary').onclick=()=>{if(action)send(action)};
el('contact').onclick=()=>{
  el('copy-qq').textContent='复制 QQ 号';
  el('mail').hidden=!el('mail').hidden;
  el('contact').setAttribute('aria-expanded',String(!el('mail').hidden));
};
el('write').onclick=()=>send('contact');
for(const [id,cmd] of Object.entries({official:'official',credit:'credit',guide:'guide',scenario:'failure',update:'update',retry:'check'}))el(id).onclick=()=>send(cmd);
send('check');
