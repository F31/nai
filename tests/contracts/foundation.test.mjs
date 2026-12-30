import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {join} from 'node:path';
import {validators,readJson} from '../../scripts/contracts/validation.mjs';
const check=await validators();
test('root manifest is exact, isolated and never carries credentials',()=>{
 const root={kind:'nai-foundation-v2',schema_version:2,owner:'00000000-0000-0000-0000-000000000001'};
 assert.equal(check.foundationRoot(root),true);
 for(const bad of [{...root,kind:'nai-legacy'},{...root,schema_version:1},{...root,owner:'client actor'},{...root,api_key:'fixture'}])assert.equal(check.foundationRoot(bad),false);
});
test('foundation wire keeps actor authority out of untrusted commands and separates stop outcomes',async()=>{
 const source=await readFile('schemas/workbench/foundation.proto','utf8');
 assert.doesNotMatch(source,/\bactor(?:_id)?\s*=/);assert.match(source,/oneof operation/);
 for(const field of ['outcome_unknown_count','dispatch_in_flight','already_submitted'])assert.ok(source.includes(field));
 assert.doesNotMatch(source,/bytes (pcm|pixels)/);
});
test('only the implemented foundation command is frozen; future domain services stay draft',async()=>{
 const catalog=await readJson('schemas/catalog/capabilities.json');const c=catalog.capabilities.find(c=>c.id==='workbench.foundation@1');
 assert.equal(c.stage,'frozen');assert.equal(c.request,'nai.workbench.v1.FoundationRequest');assert.equal(c.response,'nai.workbench.v1.FoundationResponse');
 for(const id of ['content.objects@1','live.program@1','delivery.dispatch@1'])assert.equal(catalog.capabilities.find(c=>c.id===id).stage,'draft');
});
test('native UI is not a second database writer',async()=>{
 // foundation.sqlite has exactly one writer: the foundation engine, through
 // Store::open -> root::open. The desktop shell persists V6 state in its own
 // data root (nai.db) via DataRoot, a physically separate database that
 // even rejects a legacy foundation.sqlite. A Cargo.toml dependency name cannot
 // tell which database the code actually writes, so assert on the write entry
 // points themselves: the shell must never reference them, the engine must,
 // and the workbench store must stay on its own file. Only a real second writer turns this red.
 const src='apps/workbench-desktop/src';
 const files=(await readdir(src,{recursive:true})).filter(f=>f.endsWith('.rs'));
 for(const f of files){
  const code=await readFile(join(src,f),'utf8');
  assert.doesNotMatch(code,/\bfoundation\.sqlite\b|\bStore::open\b|\broot::open\b|\bfoundation_v2\.sql\b|\bcreate_root\b|\binitialize_root\b/,`native UI ${f} references a foundation write entry point`);
 }
 const engine=await readFile('apps/workbench-engine/src/bin/foundation.rs','utf8');assert.match(engine,/\bStore::open\b/);
 const root=await readFile('adapters/storage-sqlite/src/root.rs','utf8');assert.match(root,/"foundation\.sqlite"/);
 const store=await readFile('adapters/storage-sqlite/src/workbench_store.rs','utf8');assert.match(store,/"nai\.db"/);assert.match(store,/IncompatibleDatabase/);
 const schema=await readFile('schemas/storage/foundation-v2.sql','utf8');assert.match(schema,/UNIQUE|PRIMARY KEY/);assert.match(schema,/attempts BETWEEN 0 AND 1/);assert.match(schema,/command_results/);assert.match(schema,/actual_minor INTEGER/);
});
