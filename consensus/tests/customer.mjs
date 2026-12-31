// Plays the script of `page.html` as a browser does, for somebody who writes `message`, clicks on Send, and goes on writing while it leaves. Prints what
// they read then, and what is left in the box.
//
//   node customer.mjs <page.html> <http://host:port/> <message>
import { webcrypto } from "node:crypto";
import { readFileSync } from "node:fs";

const [page, address, message] = process.argv.slice(2);
const script = readFileSync(page, "utf8").match(/<script>([\s\S]*)<\/script>/)[1];
const said = { value: "" }, button = {}, form = { message: { value: message } };
globalThis.crypto ??= webcrypto;
globalThis.document = { querySelector: name => ({ form, output: said, button })[name] };
const fetched = globalThis.fetch;
globalThis.fetch = (path, request) => fetched(new URL(path, address), request);
(0, eval)(script);
const sent = form.onsubmit({ preventDefault() {} });
const isClosed = Boolean(form.message.readOnly), isSending = Boolean(button.disabled);
await sent;
if (isSending !== isClosed) throw new Error("what is written while the message leaves is lost without a word");
if (form.message.readOnly) throw new Error("the box stays closed");
console.log(said.value);
console.log(form.message.value);
