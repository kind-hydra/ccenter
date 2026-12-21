import { build } from "esbuild";
import JavaScriptObfuscator from "javascript-obfuscator";
import fs from "node:fs";
const r = await build({ entryPoints:["src/main.mjs"], bundle:true, minify:true, format:"esm", target:"es2020", write:false, outfile:"../main.js" });
const code = r.outputFiles[0].text;
const ob = JavaScriptObfuscator.obfuscate(code, {
  compact:true, controlFlowFlattening:true, controlFlowFlatteningThreshold:0.5,
  stringArray:true, stringArrayThreshold:0.75, stringArrayEncoding:["rc4"], stringArrayRotate:true, stringArrayShuffle:true,
  splitStrings:true, splitStringsChunkLength:8, numbersToExpressions:true, transformObjectKeys:true,
  identifierNamesGenerator:"hexadecimal", renameGlobals:false, selfDefending:false, debugProtection:false, target:"browser"
});
fs.writeFileSync("../main.js", ob.getObfuscatedCode());
console.log("main.js rebuilt + obfuscated");
