// Check the index, not just the working copy. Never print matching contents.
const fs=require('node:fs');
const {execFileSync}=require('node:child_process');
const assert=require('node:assert/strict');
const version=require('../package.json').version;
assert.match(version,/^\d+\.\d+\.\d+$/);
const lock=require('../package-lock.json');
const read=f=>fs.readFileSync(f,'utf8');
for(const v of [lock.version,lock.packages[''].version,require('../src-tauri/tauri.conf.json').version,
 read('src-tauri/Cargo.toml').match(/^version\s*=\s*"([^"]+)"/m)?.[1],
 read('src-tauri/Cargo.lock').match(/name = "nexus-launcher"\s+version = "([^"]+)"/)?.[1]]){
 assert.equal(v,version,'Sincronizza le versioni npm, Cargo e Tauri.');
}
const forbidden=/(?:^|\/)(?:\.env[^/]*|node_modules|target|dist|outputs|\.aws|\.ssh|portable-data|[^/]*webview2[^/]*|Cookies(?:-journal)?|Login Data|\.npmrc|\.git-credentials|.*\.(?:exe|dll|msi|zip|7z|db|log|bak|sqlite|pem|pfx|p12|key))($|\/)/i;
const rules=[
 /[a-z]:[\\/]+(?:users|documents and settings)[\\/]+[^\s\\/:*?"<>|]+|[\\/]Documents[\\/]Codex[\\/]|[\\/]\.codex[\\/]|\/(?:home|Users)\/[\w.-]+\//i,
 /github_pat_[A-Za-z0-9_]{35,}|gh[pousr]_[A-Za-z0-9]{30,}|(?:AKIA|ASIA)[A-Z0-9]{16}|sk-(?:proj-)?[a-zA-Z0-9_-]{30,}|xox[baprs]-[A-Za-z0-9-]{18,}|AIza[0-9A-Za-z_-]{35}|-----BEGIN [\w ]*PRIVATE KEY-----\r?\n[A-Za-z0-9+/\r\n=]{40,}|eyJ[a-zA-Z0-9_-]{15,}\.eyJ[a-zA-Z0-9_-]{10,}\.[a-zA-Z0-9_-]{12,}/,
 /\b(?:api[_-]?key|client[_-]?secret|auth[_-]?token|access[_-]?token|refresh[_-]?token|password|passwd|secret|private[_-]?key|cookie|authorization|connectionstring)["']?\s*[:=]\s*["'][^"'$\s]{6,}|\bbearer\s+[a-z0-9+=/_-]{25,}|\bbasic\s+[a-z0-9+/]{20,}={0,2}(?![\w+/-])|https?:\/\/[^/\s:\x00-\x1f]{1,60}:[^/\s@\x00-\x1f]{4,80}@|[?&](?:access_token|token|key|auth|api_key|password|sig)=[a-zA-Z0-9_-]{15,}/i,
 /SQLite format 3\x00/
];
function scan(name,b){
 const docs=[b.toString('latin1')];
 if(b.includes(0))docs.push(b.toString('utf16le'),b.subarray(1).toString('utf16le'));
 for(const text of docs) for(const [i,re] of rules.entries()) if(re.test(text)){
   throw Error('Verifica manuale necessaria per '+name+' (regola '+(i+1)+')');
 }
}
const git=(...args)=>execFileSync('git',args,{maxBuffer:32*1024*1024});
const entries=git('ls-files','--stage','-z').toString('utf8').split('\0').filter(Boolean);
assert(entries.length>0,'Nessun file in indice');
for(const entry of entries){
 const [,mode,sha,name]=/^(\d+) ([0-9a-f]+) 0\t(.+)$/s.exec(entry)||[];
 assert(name&&['100644','100755'].includes(mode)&&!forbidden.test(name),'File non ammesso '+name);
 scan(name,git('cat-file','blob',sha));
}
for(const f of process.argv.slice(2))scan(f,fs.readFileSync(f));
console.log('Verificati '+entries.length+' file in indice e '+(process.argv.length-2)+' componenti della distribuzione '+version+'.');
