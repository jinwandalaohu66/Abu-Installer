// Only metadata crosses this service. Binaries stay with their publishers.
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdir,readFile,rename,writeFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';

const exec=promisify(execFile);
export const manifest='https://github.com/Wangnov/codex-app-mirror/releases/latest/download/release-manifest.json';
export const TTL=30*60_000, MAX_AGE=24*60*60_000;
const version=/^\d{1,6}(\.\d{1,6}){2,3}$/;
export const targets=['windows-x64','windows-arm64','mac-arm64','mac-x64'];
export const assetName=key=>'Abu-'+key+(key.startsWith('mac')?'.zip':'.exe');
function validSize(n) {return Number.isSafeInteger(n)&&n>0&&n<=2*1024**3}
const sha=s=>typeof s==='string'&&/^[0-9a-f]{64}$/i.test(s);
export function parseRelease(m) {
  if(m?.schemaVersion!==5 || m.derived?.prerelease!==false || m.derived?.publishLatest!==true)
    throw Error('未识别的发布清单或预发布版');
  const {windows,macos}=m.sources||{};
  const apps={},hashes=m.derived.latestChecksums||{};
  for(const cpu of ['x64','arm64']){
    const win=windows?.architectures?.[cpu], mac=macos?.[cpu];
    if(windows?.productId==='9PLM9XGG6VKS' && windows.updateManifest?.packageIdentity==='OpenAI.Codex' &&
       win?.downloadable===true && win.architecture===cpu && version.test(win.version) &&
       sha(hashes[win.packageMoniker+'.Msix']) &&
       win.packageMoniker==='OpenAI.Codex_'+win.version+'_'+cpu+'__2p2nqsd0c76g0' && validSize(win.contentLength))
      apps['windows-'+cpu]={version:win.version,bytes:win.contentLength};
    if(mac?.downloadable===true && mac.bundleIdentifier==='com.openai.codex' &&
       mac.teamIdentifier==='2DC432GLL2' && version.test(mac.bundleShortVersion) && validSize(mac.contentLength) &&
       sha(mac.sha256) && hashes['Codex-mac-'+cpu+'.dmg']===mac.sha256)
      apps['mac-'+cpu]={version:mac.bundleShortVersion,bytes:mac.contentLength,
        minimum:/^\d{1,3}(\.\d+){0,2}$/.test(mac.minimumSystemVersion)?mac.minimumSystemVersion:null};
  }
  if(!Object.keys(apps).length)throw Error('没有有效的稳定版安装包');
  return {apps,publishedAt:new Date(m.publishedAt||m.generatedAt).toISOString()};
}

export function parseAssistant(r,repo) {
  const out={};
  if(!/^[\w-]+\/[\w.-]+$/.test(repo)||!/^v\d+\.\d+\.\d+$/.test(r?.tag_name)||r.draft!==false||r.prerelease!==false)return out;
  for(const key of targets){
    const filename=assetName(key),asset=r.assets?.find(a=>a.name===filename);
    const url='https://github.com/'+repo+'/releases/download/'+r.tag_name+'/'+filename;
    if(asset?.browser_download_url!==url||!validSize(asset.size)||!/^sha256:[a-f0-9]{64}$/.test(asset.digest))continue;
    out[key]={version:r.tag_name.slice(1),url,bytes:asset.size,sha256:asset.digest.slice(7)};
  }
  return out;
}
export async function readJSON(url){
  const {stdout}=await exec('curl',['-q','--fail','--silent','--show-error','--location','--max-redirs','5',
    '--proto','=https','--proto-redir','=https','--connect-timeout','6','--max-time','20',
    '--max-filesize','2097152','--user-agent','AbuGuide-ReleaseReader/1.0',url],{maxBuffer:2097152});
  return JSON.parse(stdout);
}
export function cache(fetcher, initial=null, clock=Date.now, save=async()=>{}){
  let value=initial, next=(value?.checkedAt||0)+TTL, active, failures=0;
  if(!initial || value.checkedAt>clock()) {next=0;value=null}
  async function refresh(){
    try{
      const payload=await fetcher();
      value={...payload,checkedAt:clock()};
      failures=0;next=clock()+TTL;
      try{await save(value)}catch(e){console.warn('版本缓存写入失败',e.code)}
    }catch(e){
      next=clock()+Math.min(TTL,60000*2**Math.min(failures++,5));
      console.warn('版本检查暂不可用',e.message.slice(0,110));
    }
  }
  return async function get(wait=false){
    if(!active && clock()>=next)active=refresh().finally(()=>{active=null});
    if(wait||!value||clock()-value.checkedAt>MAX_AGE)await active;
    if(!value||clock()-value.checkedAt>MAX_AGE)return {stale:true};
    return {...value,stale:clock()-value.checkedAt>=TTL};
  };
}
const dir=new URL('./output/catalog/',import.meta.url);
export async function readers(repo,load=readJSON){
  await mkdir(dir,{recursive:true});
  async function disk(name,fetcher){
    const file=new URL(name+'.json',dir);
    const old=await readFile(file,'utf8').then(JSON.parse).catch(()=>null);
    return cache(fetcher,old,Date.now,async body=>{
      const tmp=new URL(name+'-'+process.pid+'.tmp',dir);
      await writeFile(tmp,JSON.stringify(body)+'\n');await rename(tmp,file);
    });
  }
  const application=await disk('desktop',async()=>parseRelease(await load(manifest)));
  let assistant=async()=>({helpers:{}});
  if(repo){
    if(!/^[\w-]+\/[\w.-]+$/.test(repo))throw Error('ABU_PUBLIC_REPO 格式错误');
    assistant=await disk('abu-'+repo.replace('/','-'),async()=>{
      const helpers=parseAssistant(await load('https://api.github.com/repos/'+repo+'/releases/latest'),repo);
      if(!Object.keys(helpers).length)throw Error('没有通过校验的助手版本');
      return {helpers};
    });
  }
  return async wait=>{
    const [a,b]=await Promise.all([application(wait),assistant(wait)]);
    return {...a,helpers:b.helpers||{},helperStale:b.stale||false,repo:repo||null};
  };
}
if(process.argv[1]===fileURLToPath(import.meta.url)){
  const get=await readers(process.env.ABU_PUBLIC_REPO);
  const data=await get(true);
  if(!data.apps)throw Error('没有可信版本可供发布');
  console.log(JSON.stringify(data,null,2));
}
