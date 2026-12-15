// Adapter only: local CLI auth, settings and permission policy stay with each agent.
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { pathToFileURL } from 'node:url';

export function command(agent, session, prompt) {
  if (session && !/^[A-Za-z0-9_-]{1,200}$/.test(session)) throw new Error('Invalid session ID');
  switch (agent) {
    case 'codex': return { bin:'codex', args: session ? ['exec','resume','--json',session,'-'] : ['exec','--json','-'], stdin:prompt };
    case 'claude': return { bin:'claude', args:['-p','--output-format','stream-json','--verbose', ...(session?['--resume',session]:[])], stdin:prompt };
    case 'gemini': return { bin:'gemini', args:['--output-format','stream-json', ...(session?['--resume',session]:[]),'--prompt',prompt], stdin:'' };
    default: throw new Error('Unknown agent');
  }
}
export function normalize(agent, v) {
  const out=[];
  const emit=(type,text)=>{if(typeof text==='string' && text.length)out.push({type,text});};
  const session=agent==='codex' && v.type==='thread.started' ? v.thread_id : ['system','init'].includes(v.type)?v.session_id:undefined;
  emit('session',session);
  if(agent==='codex') {
    const i=v.item??{};
    if(v.type==='item.completed' && i.type==='agent_message') emit('answer',i.text);
    if(v.type==='item.started' && ['command_execution','mcp_tool_call','file_change','web_search'].includes(i.type)) emit('progress',`Tool: ${i.type}`);
    if(v.type==='turn.failed'||v.type==='error') emit('error',v.error?.message??v.message??'Agent reported an error');
  } else if(agent==='claude') {
    if(v.type==='assistant') for(const b of v.message?.content??[]) {
      if(b.type==='text')emit('answer',b.text);
      if(b.type==='tool_use')emit('progress',`Tool: ${b.name}`);
    }
    if(v.type==='result' && v.is_error)emit('error',Array.isArray(v.errors)?v.errors.join('\n'):v.result??'Agent reported an error');
  } else if(agent==='gemini') {
    if(v.type==='message' && v.role==='assistant')emit(v.delta?'delta':'answer',v.content);
    if(v.type==='tool_use')emit('progress',`Tool: ${v.tool_name??'unknown'}`);
    if(v.type==='error'||(v.type==='result' && v.status==='error'))emit('error',v.message??v.error?.message??'Agent reported an error');
  }
  return out;
}
async function main() {
  let raw=''; for await(const part of process.stdin){raw+=part;if(raw.length>1_000_000)throw new Error('Request too large');}
  const req=JSON.parse(raw);
  const spec=command(req.agent,req.session,req.prompt);
  const send=v=>process.stdout.write(JSON.stringify(v)+'\n');
  const child=spawn(spec.bin,spec.args,{cwd:req.cwd, shell:false,stdio:['pipe','pipe','pipe']});
  child.stdin.on('error',()=>{}); child.stdin.end(spec.stdin);
  let hadError=false;
  // Keep the bridge alive while the child winds down so the Rust parent can escalate.
  process.on('SIGTERM',()=>{hadError=true;child.kill('SIGTERM');});
  createInterface({input:child.stdout}).on('line',line=>{
    try{for(const event of normalize(req.agent,JSON.parse(line))){if(event.type==='error')hadError=true;send(event);}}
    catch {send({type:'progress',text:line.slice(0,4000)});}
  });
  createInterface({input:child.stderr}).on('line',line=>send({type:'stderr',text:line.slice(0,4000)}));
  child.on('error',e=>{hadError=true;send({type:'error',text:e.message});});
  child.on('close',(code,signal)=>{send({type:'exit',text:signal??String(code),ok:code===0&&!hadError});process.exitCode=code===0&&!hadError?0:1;});
}
if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href)main().catch(e=>{console.log(JSON.stringify({type:'error',text:e.message}));process.exitCode=1;});
