// Exercise the installed stdio protocol and the real window. Run after cargo build.
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {mkdtempSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {resolve, join} from 'node:path';
import {once} from 'node:events';
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';

const cuts = process.argv.includes('--cuts');
const scad = process.argv.includes('--scad');
const folder = scad ? mkdtempSync(resolve('target', "SCAD holder's ")) : undefined;
const root = scad ? join(folder, 'Part A') : undefined;
if (scad) {
  mkdirSync(root);
  writeFileSync(join(folder, 'outside.scad'), 'cube(99);');
}
const executable = process.argv.slice(2).find(arg => !['--scad','--cuts'].includes(arg)) ?? 'target/debug/makerworkbox-desktop';
const child = spawn(executable, scad ? ['mcp',root] : cuts ? ['--mcp','--cuts'] : ['--mcp'],
  {windowsHide:true, stdio:['pipe','pipe','inherit']});
const lines = createInterface({input:child.stdout});
const timer = setTimeout(() => { child.kill(); throw Error('Desktop session timed out'); }, 30000);
let id = 0;
const responses = lines[Symbol.asyncIterator]();

function send(body) {
  child.stdin.write(JSON.stringify({jsonrpc:'2.0', ...body}) + '\n');
}
async function request(method, params) {
  send({id: ++id, method, params});
  for (;;) {
    const {value, done} = await responses.next();
    assert(!done, 'Unexpected end of desktop session');
    const reply = JSON.parse(value);
    if (reply.id !== id) continue;
    assert(!reply.error, JSON.stringify(reply.error));
    return reply.result;
  }
}
const call = (name, args = {}) => request('tools/call', {name, arguments:args});
async function state(name, args) {
  const reply = await call(name, args);
  assert(!reply.isError,reply.content[0].text);
  return JSON.parse(reply.content[0].text);
}
async function ready(revision) {
  for (let i=0; i<60; i++) {
    const value = await state(cuts ? 'inspect_cuts' : 'inspect_bin');
    assert.equal(value.revision,revision);
    if (value.ready) return value;
    await delay(75);
  }
  throw Error('Preview did not become ready');
}
try {
  await request('initialize',{protocolVersion:'2025-06-18',capabilities:{},clientInfo:{name:'desktop-test',version:'1'}});
  send({method:'notifications/initialized'});
  const list = await request('tools/list',{});
  if (scad) {
    assert.deepEqual(list.tools.map(t => t.name).sort(), [
      'check','documentation','edit_source','evaluate','export_model','format_source',
      'list_files','parameters','read_source','screenshot'
    ]);
    const path = 'main.scad';
    const created = await state('edit_source',{path,text:'cube(3);'});
    assert.equal((await state('evaluate',{path})).summary.volume,27);
    await state('edit_source',{path,version:created.version,text:'cube(4);'});
    assert((await call('edit_source',{path,version:created.version,text:'cube(5);'})).isError);
    assert.equal(readFileSync(join(root,path),'utf8'),'cube(4);');
    assert((await call('read_source',{path:'../outside.scad'})).isError);
    assert((await call('edit_source',{path:'../new.scad',text:'cube(1);'})).isError);
    assert((await call('export_model',{path,output:'../outside.stl'})).isError);
    const shot = await call('screenshot',{path,width:240,height:180});
    assert.equal(shot.content[0].mimeType,'image/png');
    const image = Buffer.from(shot.content[0].data,'base64');
    assert.equal(image.readUInt32BE(16),240);
    assert.equal(image.readUInt32BE(20),180);
    await state('export_model',{path,output:'part.stl'});
    assert.equal(readFileSync(join(root,'part.stl')).readUInt32LE(80),12);
    const ended = once(child,'exit');
    child.stdin.end();
    assert.equal((await ended)[0],0);
    console.log('Validated SCAD project access, versions, evaluation, picture, export and disconnect.');
  } else if (cuts) {
    assert.deepEqual(list.tools.map(t=>t.name).sort(),['edit_cuts','inspect_cuts','screenshot','undo','view_cut']);
    const first = await ready(1);
    assert(!first.dirty && !first.bin);
    const {job,plan} = first.cuts;
    assert.equal(plan.layouts.length,2);
    assert.equal(first.cuts.alternatives[0].placed,19);
    const revision = first.revision;
    assert((await call('view_cut',{revision,page:2})).isError);
    assert((await call('view_cut',{revision,page:1,step:999})).isError);
    assert((await call('edit_cuts',{revision,job,choice:999})).isError);
    const invalid = structuredClone(job);
    invalid.parts[0].quantity = 0;
    assert((await call('edit_cuts',{revision,job:invalid})).isError);
    const next = structuredClone(job);
    next.parts[0].length = 99999;
    const edited = await state('edit_cuts',{revision,job:next});
    assert(edited.dirty && !edited.ready && edited.cuts.plan.unplaced.length);
    assert((await call('edit_cuts',{revision,job})).isError);
    assert((await call('view_cut',{revision,page:0})).isError);
    assert((await call('screenshot',{revision})).isError);
    const restored = await state('undo',{revision:edited.revision});
    assert.deepEqual(restored.cuts.plan,plan);
    assert(!restored.dirty);
    const viewed = await state('view_cut',{revision:restored.revision,page:1,step:0});
    const current = await ready(restored.revision);
    assert(!viewed.ready && !current.dirty && current.cuts.page===1 && current.cuts.step===0);
    const shot = await call('screenshot',{revision:current.revision});
    assert.equal(shot.content[0].mimeType,'image/png',shot.content[0].text);
    const image = Buffer.from(shot.content[0].data,'base64');
    assert(image.length>1000);
    writeFileSync('target/agent-cuts.png',image);
    console.log('Validated Cuts tools, plan, invalid and stale edits, undo, page, step and capture.');
  } else {
    assert.deepEqual(list.tools.map(t=>t.name).sort(),['edit_bin','inspect_bin','screenshot','undo']);
    const first = await ready(0);
    assert.equal(first.bin.width,2);
    const invalid = await call('edit_bin',{revision:0,bin:{...first.bin,width:0}});
    assert(invalid.isError);
    const next = await state('edit_bin',{revision:0,bin:{...first.bin,width:3,columns:3}});
    assert.equal(next.revision,1);
    assert((await call('edit_bin',{revision:0,bin:first.bin})).isError);
    assert((await call('screenshot',{revision:0})).isError);
    const current = await ready(1);
    assert.equal(current.bin.columns,3);
    const shot = await call('screenshot',{revision:1});
    assert.equal(shot.content[0].mimeType,'image/png',shot.content[0].text);
    const image = Buffer.from(shot.content[0].data,'base64');
    assert.equal(image.toString('ascii',1,4),'PNG');
    assert(image.length>1000);
    writeFileSync('target/agent-bin.png',image);
    await state('undo',{revision:1});
    const restored = await ready(2);
    assert.deepEqual(restored.bin,first.bin);
    assert(!restored.dirty);
    console.log('Validated input, edit, stale request rejection, capture and undo.');
  }
} finally {
  clearTimeout(timer);
  lines.close();
  if (child.exitCode === null) child.kill();
}
