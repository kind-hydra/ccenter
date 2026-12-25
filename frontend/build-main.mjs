import { build } from "esbuild";
import JavaScriptObfuscator from "javascript-obfuscator";
import { sign } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
fs.mkdirSync("../data",{recursive:true});
const r = await build({ entryPoints:["src/main.mjs"], bundle:true, minify:true, format:"esm", target:"es2020", write:false, outfile:"../data/main.js" });
const code = r.outputFiles[0].text;
const ob = JavaScriptObfuscator.obfuscate(code, {
  compact:true, controlFlowFlattening:true, controlFlowFlatteningThreshold:0.5,
  stringArray:true, stringArrayThreshold:0.75, stringArrayEncoding:["rc4"], stringArrayRotate:true, stringArrayShuffle:true,
  splitStrings:true, splitStringsChunkLength:8, numbersToExpressions:true, transformObjectKeys:true,
  identifierNamesGenerator:"hexadecimal", renameGlobals:false, selfDefending:false, debugProtection:false, target:"browser"
});
const bundle = Buffer.from(ob.getObfuscatedCode());
const keyPath = process.env.CCENTER_BUNDLE_SIGNING_KEY || "../data/bundle-signing-private.pem";
const privateKey = fs.readFileSync(path.resolve(keyPath));
const signature = sign("sha256", bundle, { key: privateKey, dsaEncoding: "ieee-p1363" }).toString("base64");
fs.writeFileSync("../data/main.js", bundle);
fs.writeFileSync("../data/main.sig", signature + "\n");
console.log("main.js rebuilt, obfuscated, and signed");
