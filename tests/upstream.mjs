// Check only the public GitHub metadata, never the binary download routes.
import {mkdir,writeFile} from 'node:fs/promises';
import {manifest,readJSON,parseRelease,targets} from '../catalog.mjs';
import assert from 'node:assert/strict';
const sample=await readJSON(manifest);
const release=parseRelease(sample);
for(const k of targets.filter(k=>k!=='windows-arm64'))assert.ok(release.apps[k],'发布清单缺少有效的 '+k);
if(!release.apps['windows-arm64'])console.warn('上游暂无 Windows ARM64，暂不提供该版本。');
await mkdir('output/catalog',{recursive:true});
await writeFile('output/catalog/manifest.sample.json',JSON.stringify(sample));
// Keep only the package identities and digests required for a short-lived fallback.
const {windows,macos}=sample.sources;
const architectures={},mac={};
for(const a of ['x64','arm64']){
  const w=windows.architectures[a],p=macos[a];
  if(release.apps['windows-'+a])architectures[a]={architecture:a,version:w.version,
    packageMoniker:w.packageMoniker,downloadable:true,contentLength:w.contentLength};
  mac[a]=Object.fromEntries(['bundleIdentifier','teamIdentifier','bundleShortVersion','bundleVersion',
    'url','sha256','minimumSystemVersion','contentLength','downloadable'].map(k=>[k,p[k]]));
}
const snapshot={schemaVersion:sample.schemaVersion,publishedAt:release.publishedAt,
  checked:Math.floor(Date.now()/1000),
  derived:{prerelease:false,publishLatest:true,latestChecksums:sample.derived.latestChecksums},
  sources:{windows:{architectures,productId:windows.productId,updateManifest:{packageIdentity:windows.updateManifest.packageIdentity}},macos:mac}};
assert.deepEqual(parseRelease(snapshot),release);
await writeFile('output/catalog/bootstrap.json',JSON.stringify(snapshot));
console.log(release);
