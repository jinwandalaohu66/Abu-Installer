import {readFile,mkdir,writeFile,copyFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {assetName,targets} from './catalog.mjs';
const target=process.argv[2]||'';
const release=resolve('output/releases');
const apple=target.endsWith('apple-darwin');
const key=(apple?'mac-':'windows-')+(target.startsWith('aarch64-')?'arm64':'x64');
if(!targets.includes(key)||!/^(aarch64|x86_64)-(pc-windows-(msvc|gnu)|apple-darwin)$/.test(target))throw Error('未知目标');
const ver=process.env.ABU_RELEASE_VERSION||(await readFile('Cargo.toml','utf8')).match(/^version = "([\d.]+)"/m)[1];
if(!/^\d+\.\d+\.\d+$/.test(ver))throw Error('版本号无效');
const bin=resolve('output/target',process.argv.includes('--native')?'':target,'release');
const source=process.env.ABU_PUBLIC_REPO||'';
const marker='AbuAI/'+ver+' '+(source?'public:'+source:'official');
const binary=await readFile(bin+(apple?'/Abu':'/Abu.exe'));
if(!binary.includes(marker))throw Error('渠道或版本与可执行文件不一致。请用相同环境构建和打包。');
const base=assetName(key);
const path=resolve(release,base);
await mkdir(release,{recursive:true});
const run=(cmd,...args)=>execFileSync(cmd,args,{stdio:'inherit'});
if(apple){
  const app=resolve(release,'Abu.app'),contents=app+'/Contents';
  await mkdir(contents+'/MacOS',{recursive:true});await mkdir(contents+'/Resources',{recursive:true});
  await copyFile(bin+'/Abu',contents+'/MacOS/Abu');
  await copyFile('LICENSE',contents+'/Resources/LICENSE');
  await copyFile('vendor/LICENSE',contents+'/Resources/Wangnov-LICENSE');
  // ic07 and ic08 use PNG data for 128 and 256 px representations.
  const blocks=[];
  for(const [type,n] of [['ic07',128],['ic08',256]]){
    const data=execFileSync('/usr/bin/sips',['-Z',String(n),'assets/abu-icon.png','--out',contents+'/Resources/'+type+'.png']);
    const png=await readFile(contents+'/Resources/'+type+'.png');
    const header=Buffer.alloc(8);header.write(type);header.writeUInt32BE(8+png.length,4);blocks.push(header,png);
  }
  const icon=Buffer.concat([Buffer.from('icns0000'),...blocks]);icon.writeUInt32BE(icon.length,4);
  await writeFile(contents+'/Resources/Abu.icns',icon);
  await writeFile(contents+'/Info.plist','<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>'+
    Object.entries({CFBundleExecutable:'Abu',CFBundleName:'阿布 AI 助手',CFBundleDisplayName:'阿布 AI 助手',CFBundleIdentifier:'org.byabu.assistant',CFBundlePackageType:'APPL',CFBundleIconFile:'Abu',CFBundleVersion:ver,CFBundleShortVersionString:ver,LSMinimumSystemVersion:'13.0'}).map(([k,v])=>'<key>'+k+'</key><string>'+v+'</string>').join('')+'<key>NSHighResolutionCapable</key><true/></dict></plist>');
  run('/usr/bin/codesign','--force','--sign','-',app);
  run('/usr/bin/codesign','--verify','--strict',app);
  run('/usr/bin/ditto','-c','-k','--keepParent',app,path);
}else{
  const exe=binary;
  const pe=exe.readUInt32LE(0x3c);
  if(exe.readUInt16LE(0)!==0x5a4d || exe.readUInt32LE(pe)!==0x4550 ||
     exe.readUInt16LE(pe+4)!==(key.endsWith('arm64')?0xaa64:0x8664) ||
     exe.readUInt16LE(pe+24+68)!==2 || exe.includes('WebView2Loader.dll') ||
     !exe.includes('Microsoft.Windows.Common-Controls') || !exe.includes('Copyright (c) 2026 Wangnov'))
    throw Error('Windows 文件的系统架构、单文件依赖、Windows 清单或许可检查失败');
  await copyFile(bin+'/Abu.exe',path);
}
const file=await readFile(path);
const meta={version:ver,bytes:file.length,sha256:createHash('sha256').update(file).digest('hex'),mirrorRepo:source||null};
await writeFile(path+'.json',JSON.stringify(meta)+'\n');
console.log(base,meta);
