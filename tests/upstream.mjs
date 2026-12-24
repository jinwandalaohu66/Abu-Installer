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
console.log(release);
