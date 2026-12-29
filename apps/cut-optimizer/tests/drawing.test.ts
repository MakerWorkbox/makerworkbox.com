import {test} from 'node:test';
import assert from 'node:assert/strict';
import {divisions, locatePart, sequence} from '../src/drawing.ts';
import {example} from '../src/example.ts';
import type {Layout} from '../src/engine.ts';

const first = {instance:'one',part:example.parts[0],x:0,y:0,w:10,h:20,rotated:false};
const second = {...first,instance:'two',rotated:true};
const sheet:Layout = {instance:'s1',stock:{...example.stock[0],length:100,width:50},
  placements:[first],free:[],cuts:[
    {axis:'x',at:40,from:2,to:48,kerf:3},
    {axis:'x',at:70,from:2,to:48,kerf:3},
  ]};

test('a selected copy stays selected across sheets and an unplaced part has no target',()=>{
  const other = {...sheet,instance:'s2',placements:[second]};
  assert.equal(locatePart([sheet, other], first.part.id, second)?.layout, other);
  assert.equal(locatePart([sheet, other], first.part.id, null)?.placement, first);
  assert.equal(locatePart([sheet], 'unplaced', second), undefined);
});
test('ruler always includes both stock edges and respects a tick budget',()=>{
  assert.deepEqual(divisions(125.5,12,90),[0,125.5]);
  assert.equal(divisions(1000,2000,90).length,13);
});
test('the sequence uses each new blank origin after trim and kerf',()=>{
  assert.deepEqual(sequence(sheet,2,false).map(c=>[c.number,c.offset]),[[1,38],[2,27]]);
});
