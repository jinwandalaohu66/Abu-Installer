import test from 'node:test';
import assert from 'node:assert/strict';
import {TTL, MAX_AGE, targets, assetName, parseAssistant, parseRelease, cache} from '../catalog.mjs';

function sample(minor=2){
  const w={productId:'9PLM9XGG6VKS',updateManifest:{packageIdentity:'OpenAI.Codex'},architectures:{}};
  const macos={},latestChecksums={};
  for(const [index,cpu] of ['x64','arm64'].entries()){
    const version='26.'+minor+'.'+index+'.0';
    const packageMoniker='OpenAI.Codex_'+version+'_'+cpu+'__2p2nqsd0c76g0';
    w.architectures[cpu]={architecture:cpu,packageMoniker,version,downloadable:true,contentLength:120+index};
    latestChecksums[packageMoniker+'.Msix']='a'.repeat(64);
    const sha256='b'.repeat(64);
    macos[cpu]={downloadable:true,sha256,contentLength:320+index,bundleIdentifier:'com.openai.codex',
      teamIdentifier:'2DC432GLL2',bundleShortVersion:'26.'+minor+'.'+(index+20)};
    latestChecksums['Codex-mac-'+cpu+'.dmg']=sha256;
  }
  return {schemaVersion:5,derived:{publishLatest:true,prerelease:false,latestChecksums},
    publishedAt:'2026-01-01T00:00:00Z',sources:{windows:w,macos}};
}

test('different platform and processor packages retain their own versions and sizes',()=>{
  const {apps}=parseRelease(sample());
  assert.deepEqual(targets.map(k=>apps[k].version),['26.2.0.0','26.2.1.0','26.2.21','26.2.20']);
  assert.deepEqual(targets.map(k=>apps[k].bytes),[120,121,321,320]);
});
test('reject an unknown schema, withdrawn release, prerelease or empty checksums',()=>{
  for(const change of [m=>m.schemaVersion++,m=>m.derived.publishLatest=false,
    m=>m.derived.prerelease=true,m=>m.derived.latestChecksums={},m=>m.publishedAt='invalid']){
    const m=sample();change(m);assert.throws(()=>parseRelease(m));
  }
});
test('do not default to a different CPU when a package fails validation',()=>{
  const m=sample();
  m.sources.windows.architectures.x64.packageMoniker='other';
  m.sources.macos.arm64.sha256='f'.repeat(64);
  m.sources.macos.x64.teamIdentifier='untrusted';
  assert.deepEqual(Object.keys(parseRelease(m).apps),['windows-arm64']);
  m.sources.windows.architectures.arm64.contentLength=-1;
  assert.throws(()=>parseRelease(m));
});
test('one refresh per period, including after restarting with a saved catalog',async()=>{
  let time=1_000_000,calls=0,saved;
  const update=async()=>parseRelease(sample(++calls));
  const load=cache(update,null,()=>time,async x=>{saved=x});
  const batch=await Promise.all(Array.from({length:60},()=>load(true)));
  assert.equal(calls,1);assert.equal(batch[0].apps['windows-x64'].version,'26.1.0.0');
  const again=cache(update,saved,()=>time);
  time+=TTL-1;
  await again(true);assert.equal(calls,1);
  time++;
  assert.equal((await again(true)).apps['windows-x64'].version,'26.2.0.0');
  assert.equal(calls,2);
});
test('bad responses keep known versions temporarily, back off, expire and recover',async()=>{
  let time=1,calls=0,healthy=true;
  const load=cache(async()=>{calls++;return parseRelease(healthy?sample(calls):{})},null,()=>time);
  await load(true);healthy=false;time+=TTL;
  const stale=await load(true);assert.equal(stale.stale,true);
  assert.equal(stale.apps['mac-x64'].version,'26.1.20');
  await load(true);assert.equal(calls,2);
  time+=MAX_AGE;
  assert.deepEqual(await load(true),{stale:true});assert.equal(calls,3);
  time+=TTL;healthy=true;assert.equal((await load(true)).apps['mac-x64'].version,'26.4.20');
});
test('only stable assets of the correct project, tag and exact filename are eligible',()=>{
  const repo='owner/abu';
  const r={tag_name:'v2.0.0',draft:false,prerelease:false,assets:targets.map(k=>{
    const name=assetName(k);
    return {name,size:1000,digest:'sha256:'+'a'.repeat(64),
      browser_download_url:'https://github.com/'+repo+'/releases/download/v2.0.0/'+name};
  })};
  assert.deepEqual(Object.keys(parseAssistant(r,repo)),targets);
  assert.deepEqual(parseAssistant({...r,draft:true},repo),{});
  assert.deepEqual(parseAssistant({...r,prerelease:true},repo),{});
  assert.deepEqual(parseAssistant(r,'other/abu'),{});
  r.assets[0].browser_download_url='https://example.org/Abu-windows-x64.exe';
  r.assets[1].digest='';r.assets[2].size=0;
  assert.deepEqual(Object.keys(parseAssistant(r,repo)),['mac-x64']);
});
