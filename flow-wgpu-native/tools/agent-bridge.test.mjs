import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { command, normalize } from './agent-bridge.mjs';
const script=fileURLToPath(new URL('./agent-bridge.mjs',import.meta.url));
test('agent commands use explicit session IDs, never latest or a shell',()=>{
  assert.deepEqual(command('codex','id-123','hello').args,['exec','resume','--json','id-123','-']);
  assert.equal(command('claude',null,'hello').stdin,'hello');
  assert.deepEqual(command('gemini','id-123','hello').args.slice(0,4),['--output-format','stream-json','--resume','id-123']);
  assert.throws(()=>command('other',null,'hello'));assert.throws(()=>command('codex','bad;rm','hello'));
});
test('codex session, output and tool events',()=>{
  assert.deepEqual(normalize('codex',{type:'thread.started',thread_id:'id'}),[{type:'session',text:'id'}]);
  assert.deepEqual(normalize('codex',{type:'item.completed',item:{type:'agent_message',text:'done'}}),[{type:'answer',text:'done'}]);
  assert.equal(normalize('codex',{type:'item.started',item:{type:'command_execution'}})[0].type,'progress');
});
test('Claude session, tool, response and failure events',()=>{
  assert.equal(normalize('claude',{type:'system',session_id:'id'})[0].text,'id');
  assert.deepEqual(normalize('claude',{type:'assistant',message:{content:[{type:'tool_use',name:'Bash'},{type:'text',text:'done'}]}}),[{type:'progress',text:'Tool: Bash'},{type:'answer',text:'done'}]);
  assert.equal(normalize('claude',{type:'result',is_error:true,result:'denied'})[0].type,'error');
});
test('Gemini session and streaming delta',()=>{
  assert.equal(normalize('gemini',{type:'init',session_id:'id'})[0].type,'session');
  assert.deepEqual(normalize('gemini',{type:'message',role:'assistant',delta:true,content:'hello'}),[{type:'delta',text:'hello'}]);
  assert.deepEqual(normalize('gemini',{type:'message',role:'user',content:'private'}),[]);
});
test('real bridge subprocess with mock Codex, Claude and Gemini',()=>{
  const dir=mkdtempSync(join(tmpdir(),'flow-native-bridge-'));
  try{
    const fixtures={codex:[{type:'thread.started',thread_id:'abc'},{type:'item.completed',item:{type:'agent_message',text:'ok'}}],claude:[{type:'system',session_id:'abc'},{type:'assistant',message:{content:[{type:'text',text:'ok'}]}}],gemini:[{type:'init',session_id:'abc'},{type:'message',role:'assistant',content:'ok',delta:true}]};
    for(const [bin,events] of Object.entries(fixtures)){
      writeFileSync(join(dir,bin),`#!/usr/bin/env node\nprocess.stdin.resume();process.stdin.on('end',()=>{for(const e of ${JSON.stringify(events)})console.log(JSON.stringify(e));console.error('mock stderr')});\n`,{mode:0o755});
      const res=spawnSync(process.execPath,[script],{input:JSON.stringify({agent:bin,session:null,prompt:'test; $(echo unsafe)',cwd:dir}),encoding:'utf8',env:{...process.env,PATH:dir+':'+process.env.PATH},timeout:5000});
      assert.equal(res.status,0,res.stderr);const v=res.stdout.trim().split('\n').map(JSON.parse);
      assert(v.some(e=>e.type==='session'&&e.text==='abc'));assert(v.some(e=>['answer','delta'].includes(e.type)&&e.text==='ok'));assert(v.some(e=>e.type==='stderr'));assert.equal(v.at(-1).ok,true);
    }
    writeFileSync(join(dir,'codex'),'#!/usr/bin/env node\nconsole.log(JSON.stringify({type:"error",message:"mock denied"}));process.exitCode=1;\n',{mode:0o755});
    const res=spawnSync(process.execPath,[script],{input:JSON.stringify({agent:'codex',prompt:'test',cwd:dir}),encoding:'utf8',env:{...process.env,PATH:dir+':'+process.env.PATH},timeout:5000});
    assert.equal(res.status,1);assert.equal(JSON.parse(res.stdout.trim().split('\n').at(-1)).ok,false);
  }finally{rmSync(dir,{recursive:true,force:true});}
});
