// The two wires (I2C) of the nRF52840 with their direct access to the memory, that Renode does not have (product specification, 6.31), and at
// their end an EEPROM 24LC256: 32 KB, an address on two bytes, and no answer while it writes.

using System;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals.I2C
{
    public class TwoWiresWithEeprom : IDoubleWordPeripheral, IKnownSize
    {
        public TwoWiresWithEeprom(IMachine machine)
        {
            bus = machine.GetSystemBus(this);
            Array.Fill(memory, (byte)0xFF);
        }

        // The memory keeps what it holds without power.
        public void Reset()
        {
            Array.Clear(registers, 0, registers.Length);
            silences = 0;
        }

        public uint ReadDoubleWord(long offset)
        {
            return registers[offset / 4];
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            if(offset == ErrorSource)
            {
                registers[offset / 4] &= ~value; // a one takes the error away
                return;
            }
            registers[offset / 4] = value;
            if(value != 1)
            {
                return;
            }
            switch(offset)
            {
            case StartSending:
                Send();
                break;
            case StartReceiving:
                Receive();
                break;
            case Stop:
                Stopped();
                break;
            }
        }

        public long Size => 0x1000;

        private void Send()
        {
            if(!Answers())
            {
                return;
            }
            var sent = bus.ReadBytes(registers[SendPointer / 4], (int)registers[SendCount / 4]);
            registers[SendAmount / 4] = (uint)sent.Length;
            if(sent.Length >= 2)
            {
                place = ((sent[0] << 8) | sent[1]) % memory.Length;
                for(var index = 2; index < sent.Length; index++)
                {
                    // Past the end of a page of 64 bytes, it goes on at the start of this page.
                    memory[(place & ~63) | ((place + index - 2) & 63)] = sent[index];
                    silences = SilencesOfAWrite;
                }
            }
            registers[LastSent / 4] = 1;
            Then(LastSentThenReceive, LastSentThenStop);
        }

        private void Receive()
        {
            if(!Answers())
            {
                return;
            }
            var received = new byte[registers[ReceiveCount / 4]];
            for(var index = 0; index < received.Length; index++)
            {
                received[index] = memory[place];
                place = (place + 1) % memory.Length;
            }
            bus.WriteBytes(received, registers[ReceivePointer / 4]);
            registers[ReceiveAmount / 4] = (uint)received.Length;
            registers[LastReceived / 4] = 1;
            Then(0, LastReceivedThenStop);
        }

        private void Then(uint receive, uint stop)
        {
            if((registers[Shortcuts / 4] & receive) != 0)
            {
                Receive();
            }
            if((registers[Shortcuts / 4] & stop) != 0)
            {
                Stopped();
            }
        }

        private bool Answers()
        {
            if(registers[Address / 4] == EepromAddress && silences == 0)
            {
                return true;
            }
            silences = Math.Max(0, silences - 1);
            registers[ErrorSource / 4] |= NobodyAnswered;
            registers[Error / 4] = 1;
            return false;
        }

        private void Stopped()
        {
            registers[StoppedEvent / 4] = 1;
        }

        private int place;
        private int silences;
        private readonly IBusController bus;
        private readonly uint[] registers = new uint[0x400];
        private readonly byte[] memory = new byte[32 * 1024];

        private const int SilencesOfAWrite = 3;
        private const uint EepromAddress = 0x50;
        private const uint NobodyAnswered = 1 << 1;
        private const uint LastSentThenReceive = 1 << 7;
        private const uint LastSentThenStop = 1 << 9;
        private const uint LastReceivedThenStop = 1 << 12;

        private const long StartReceiving = 0x000;
        private const long StartSending = 0x008;
        private const long Stop = 0x014;
        private const long StoppedEvent = 0x104;
        private const long Error = 0x124;
        private const long LastReceived = 0x15C;
        private const long LastSent = 0x160;
        private const long Shortcuts = 0x200;
        private const long ErrorSource = 0x4C4;
        private const long ReceivePointer = 0x534;
        private const long ReceiveCount = 0x538;
        private const long ReceiveAmount = 0x53C;
        private const long SendPointer = 0x544;
        private const long SendCount = 0x548;
        private const long SendAmount = 0x54C;
        private const long Address = 0x588;
    }
}
