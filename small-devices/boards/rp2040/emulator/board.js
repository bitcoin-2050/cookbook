// A board with an RP2040, played by rp2040js: `node board.js <program> <port>`. Its serial port is this network port of your computer.
//
// Three parts of the chip are not in rp2040js, and are played here: the functions of its ROM that write the flash (RP2040 datasheet, 2.8.3), the
// noise of its oscillator (2.17.5), and what reads its flash ahead (2.6.3), which has nothing to do.

import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer } from "node:net";
import { BasePeripheral, Simulator } from "rp2040js";

const FLASH_START = 0x10000000;
const CYCLE_NANOSECONDS = 1e9 / 125e6;
const STEPS_AT_ONCE = 200_000;

// The ROM: a table says where each function is, by a name of two letters. Here each one is an address, and nothing is at it.
const ROM_BYTES = 0x4000;
const LOOK_UP = 0x100;
const FIRST_FUNCTION = 0x200;
const TABLE_OF_FUNCTIONS = 0x80;
const STACK_OF_THE_ROM = 0x20042000;

const romFunctions = {
  IF: () => {}, // connects the flash
  EX: () => {}, // stops reading it as memory
  FC: () => {}, // empties its cache
  CX: () => {}, // reads it as memory again
  RE: ({ flash }, start, bytes) => flash.fill(0xff, start, start + bytes),
  RP: (chip, start, source, bytes) => {
    for (let place = 0; place < bytes; place++) chip.flash[start + place] &= chip.readUint8(source + place);
  },
  C4: copy,
  MC: copy,
  S4: fill,
  MS: fill,
};
const names = Object.keys(romFunctions);

function copy(chip, target, source, bytes) {
  for (let place = 0; place < bytes; place++) chip.writeUint8(target + place, chip.readUint8(source + place));
}

function fill(chip, target, value, bytes) {
  for (let place = 0; place < bytes; place++) chip.writeUint8(target + place, value & 0xff);
}

/// The processor is in the ROM: does what the function does, and goes back to who called it.
function serveTheRom(chip, processor) {
  const address = processor.PC;
  const [first, second, third] = processor.registers;
  if (address === LOOK_UP) {
    const name = String.fromCharCode(second & 0xff, second >>> 8);
    const place = names.indexOf(name);
    if (place < 0) throw new Error(`the ROM of this board has no function ${name}`);
    processor.registers[0] = (FIRST_FUNCTION + 4 * place) | 1;
  } else {
    const name = names[(address - FIRST_FUNCTION) / 4];
    if (!name) throw new Error(`the program is lost, at ${address.toString(16)}`);
    romFunctions[name](chip, first, second, third);
  }
  processor.PC = processor.LR & ~1;
}

class NoisyOscillator extends BasePeripheral {
  readUint32(offset) {
    const [randomBit, status, isStable] = [0x1c, 0x18, 0x80001000];
    if (offset === randomBit) return randomBytes(1)[0] & 1;
    return offset === status ? isStable | 0 : 0;
  }
  writeUint32() {}
}

class NothingAhead extends BasePeripheral {
  readUint32() {
    return 0;
  }
  writeUint32() {}
}

function load(chip, path) {
  const file = readFileSync(path);
  const [parts, partBytes, count] = [file.readUInt32LE(0x1c), file.readUInt16LE(0x2a), file.readUInt16LE(0x2c)];
  for (let part = parts; part < parts + count * partBytes; part += partBytes) {
    const [kind, offset, , address, bytes] = [0, 4, 8, 12, 16].map((field) => file.readUInt32LE(part + field));
    const isLoaded = kind === 1 && bytes > 0;
    if (isLoaded) chip.flash.set(file.subarray(offset, offset + bytes), address - FLASH_START);
  }
}

const [program, port] = process.argv.slice(2);
const { rp2040: chip, clock } = new Simulator();
const { core: processor } = chip;
chip.peripherals[0x40060] = new NoisyOscillator(chip, "ROSC");
chip.peripherals[0x14000] = new NothingAhead(chip, "XIP");
const rom = new DataView(chip.bootrom.buffer);
rom.setUint16(0x14, TABLE_OF_FUNCTIONS, true);
rom.setUint16(0x18, LOOK_UP | 1, true);
load(chip, program);

let computer;
const toRead = [];
const serial = chip.uart[0];
let written = [];
serial.onByte = (byte) => written.push(byte);

function run() {
  for (let step = 0; step < STEPS_AT_ONCE; step++) {
    while (toRead.length > 0 && !serial.rxFIFO.full) serial.feedByte(toRead.shift());
    if (processor.waiting) {
      clock.tick(clock.nanosToNextAlarm);
    } else if (processor.PC < ROM_BYTES) {
      serveTheRom(chip, processor);
    } else {
      clock.tick(processor.executeInstruction() * CYCLE_NANOSECONDS);
    }
  }
  if (written.length > 0) computer?.write(Buffer.from(written));
  written = [];
  setImmediate(run);
}

// The computer is the first that says something. Another program may knock at this port, to see whether it is free: it changes nothing.
createServer((socket) => {
  socket.setNoDelay(true);
  socket.on("data", (bytes) => {
    computer ??= socket;
    if (socket === computer) toRead.push(...bytes);
  });
  socket.on("error", () => {}); // it is closed after that
  socket.on("close", () => socket === computer && process.exit(0));
}).listen(Number(port), "127.0.0.1", () => {
  // As the ROM does: with a stack, and nowhere to go back to, it goes to the start of the flash.
  [processor.SP, processor.LR, processor.PC] = [STACK_OF_THE_ROM, 0, FLASH_START];
  run();
});
