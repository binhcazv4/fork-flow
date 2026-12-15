// Run from an installed Flow checkout; exports the upstream socket contract.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const root = resolve(process.argv[2] || '..');
const graph = await import(pathToFileURL(resolve(root, 'shared/graph.mjs')));
const inspect = await import(pathToFileURL(resolve(root, 'shared/inspection.mjs')));
const types = Object.fromEntries(Object.entries(graph.inputTypes).map(([type, inputs]) => [type, {
  inputs,
  output: graph.outputType(type),
  summary: inspect.nodeInterfaces[type]?.summary || '',
}]));
process.stdout.write(JSON.stringify(types, null, 2));
