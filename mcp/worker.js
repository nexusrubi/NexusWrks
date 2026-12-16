const secret=()=>Array.from(crypto.getRandomValues(new Uint8Array(32)),x=>x.toString(16).padStart(2,"0")).join("");
const json=(v,status=200)=>Response.json(v,{status,headers:{"Cache-Control":"no-store"}});
const allowed=new Set("create set transform material rename shade visibility look_at delete duplicate select mesh get_mesh modifier edit keyframe keyframe_edit timeline world view mode sculpt sculpt_detail paint bone pose parent unparent anim_editor undo redo".split(" "));
function safe(m){
 if(m.method!=="tools/call")return ["initialize","ping","tools/list"].includes(m.method);
 const p=m.params||{}, a=p.arguments||{};
 return p.name==="scene_inspect" || (p.name==="scene_command" && allowed.has(a.action)) || (p.name==="scene_batch" && Array.isArray(a.commands)&&a.commands.length<=32&&a.commands.every(c=>allowed.has(c.action)));
}
export default {async fetch(r,e){
 const u=new URL(r.url);
 if(r.method==="POST"&&u.pathname==="/session"){
 const id=secret(),owner=secret();
 const s=e.SESSIONS.get(e.SESSIONS.idFromName(id));
 const result=await s.fetch("https://internal/init",{method:"POST",body:JSON.stringify({owner})});
 if(!result.ok)return result;
 return json({id,owner,endpoint:u.origin+"/mcp/"+id});
 }
 const match=u.pathname.match(/^\/(mcp|poll|resolve|revoke)\/([a-f0-9]{64})$/);
 if(!match)return json({error:"Not found"},404);
 return e.SESSIONS.get(e.SESSIONS.idFromName(match[2])).fetch(r);
}};
export class Session{
 constructor(ctx){this.ctx=ctx;this.jobs=new Map();}
 async fetch(r){
 const op=new URL(r.url).pathname.split("/")[1];
 if(op==="init"){
 if(await this.ctx.storage.get("owner"))return json({},409);
 const {owner}=await r.json();await this.ctx.storage.put({owner,expires:Date.now()+86400000});return json({ok:true});
 }
 const owner=await this.ctx.storage.get("owner"),expires=await this.ctx.storage.get("expires");
 if(!owner||Date.now()>expires)return json({error:"Session expired"},404);
 if(op==="mcp"&&r.method==="GET")return new Response(null,{status:405,headers:{Allow:"POST"}});
 if(r.method!=="POST")return json({},405);
 if(op!=="mcp"&&r.headers.get("Authorization")!=="Bearer "+owner)return json({},401);
 if(op==="revoke"){await this.ctx.storage.deleteAll();for(const j of this.jobs.values())j.finish(null);return json({ok:true});}
 if(op==="poll"){for(const [id,j] of this.jobs){if(!j.sent){j.sent=true;return json({id,message:j.message});}}return json({});}
 const raw=await r.text();if(raw.length>2000000)return json({},413);
 let m;try{m=JSON.parse(raw)}catch{return json({},400)}
 if(op==="resolve"){const j=this.jobs.get(m.id);if(!j)return json({},404);j.finish(m.response);return json({ok:true});}
 if(op!=="mcp"||!m||m.jsonrpc!=="2.0")return json({},400);
 if(m.id===undefined)return new Response(null,{status:202});
 const err=(message)=>json({jsonrpc:"2.0",id:m.id,error:{code:-32000,message}});
 if(!safe(m))return err("Tool not permitted in remote session");
 if(this.jobs.size>=8)return err("Session busy");
 const id=secret();
 const result=await new Promise(resolve=>{const timer=setTimeout(()=>{this.jobs.delete(id);resolve(null)},25000);this.jobs.set(id,{message:m,sent:false,finish:v=>{clearTimeout(timer);this.jobs.delete(id);resolve(v)}})});
 if(!result)return err("App offline or request timed out");
 if(m.method==="tools/list"&&result.result?.tools){result.result.tools=result.result.tools.filter(t=>["scene_inspect","scene_command","scene_batch"].includes(t.name));}
 return json(result);
 }
}
