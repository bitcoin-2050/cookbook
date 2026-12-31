// The flash controller of the nRF52840 and the upper half of its flash, that Renode does not have. As in the chip (product specification,
// 4.3, "NVMC"): a word is written only when the controller is told so, a write only turns ones into zeros, and an erase takes a page.
//
// And a power switch, that a real chip does not have: it cuts the power many times, now in the middle of a word that is written or of a page
// that is erased, now at any other moment.

using System;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    public class CuttableFlash : IDoubleWordPeripheral, IWordPeripheral, IBytePeripheral, IKnownSize
    {
        public CuttableFlash(IMachine machine, long size)
        {
            this.machine = machine;
            Size = size;
            bytes = new byte[size];
            Array.Fill(bytes, Erased);
        }

        // What is written stays without power.
        public void Reset()
        {
            stepsBeforeTheCut = null;
            CanWrite = false;
            CanErase = false;
            PlanACut();
        }

        public uint ReadDoubleWord(long offset)
        {
            return BitConverter.ToUInt32(bytes, (int)offset);
        }

        public ushort ReadWord(long offset)
        {
            return BitConverter.ToUInt16(bytes, (int)offset);
        }

        public byte ReadByte(long offset)
        {
            return bytes[offset];
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            if(!CanWrite)
            {
                this.Log(LogLevel.Error, "a write in a flash that is only read, at 0x{0:X}", offset);
                return;
            }
            var step = NextStep();
            for(var place = 0; place < 4 && step != Step.NoPower; place++)
            {
                var written = (byte)(value >> (8 * place));
                // Cut in its middle, a word has some of its zeros, and not the others.
                bytes[offset + place] &= step == Step.Cut ? (byte)(written | chance.Next(256)) : written;
            }
            WrittenWords++;
        }

        public void WriteWord(long offset, ushort value)
        {
            this.Log(LogLevel.Error, "this flash takes whole words alone, at 0x{0:X}", offset);
        }

        public void WriteByte(long offset, byte value)
        {
            this.Log(LogLevel.Error, "this flash takes whole words alone, at 0x{0:X}", offset);
        }

        public void ErasePage(long offset)
        {
            if(!CanErase)
            {
                this.Log(LogLevel.Error, "an erase that was not allowed, at 0x{0:X}", offset);
                return;
            }
            var step = NextStep();
            for(var place = offset; place < offset + PageBytes && step != Step.NoPower; place++)
            {
                bytes[place] |= step == Step.Cut ? (byte)chance.Next(256) : Erased;
            }
            ErasedPages++;
        }

        // From now on, until the power was cut this many times. The same `seed` gives the same moments.
        public void CutThePower(int times, int seed)
        {
            cutsLeft = times;
            chance = new Random(seed);
            PlanACut();
        }

        public bool CanWrite { get; set; }
        public bool CanErase { get; set; }
        public int WrittenWords { get; private set; }
        public int ErasedPages { get; private set; }
        public int CutsInAWrite { get; private set; }
        public int CutsElsewhere { get; private set; }
        public long Size { get; }

        private Step NextStep()
        {
            if(stepsBeforeTheCut == null)
            {
                return Step.Whole;
            }
            if(stepsBeforeTheCut == 0)
            {
                return Step.NoPower;
            }
            stepsBeforeTheCut--;
            if(stepsBeforeTheCut > 0)
            {
                return Step.Whole;
            }
            CutsInAWrite++;
            machine.RequestReset();
            return Step.Cut;
        }

        // One out of two: in the flash, or after some time, whatever the program does then.
        private void PlanACut()
        {
            plan++;
            if(cutsLeft == 0)
            {
                return;
            }
            cutsLeft--;
            if(chance.Next(2) == 0)
            {
                stepsBeforeTheCut = 1 + chance.Next(MostSteps);
                return;
            }
            var planned = plan;
            var moment = TimeInterval.FromMicroseconds((ulong)chance.Next(MostMicroseconds));
            machine.ScheduleAction(moment, _ =>
            {
                if(planned == plan)
                {
                    CutsElsewhere++;
                    machine.RequestReset();
                }
            });
        }

        private enum Step
        {
            Whole,
            Cut,
            NoPower,
        }

        private int cutsLeft;
        // Of the present life of the board: what was planned in the one before is void.
        private int plan;
        private int? stepsBeforeTheCut;
        private Random chance = new Random(0);
        private readonly IMachine machine;
        private readonly byte[] bytes;

        private const int MostSteps = 60;
        private const int MostMicroseconds = 100000;
        private const byte Erased = 0xFF;
        private const int PageBytes = 4096;
    }

    public class FlashController : IDoubleWordPeripheral, IKnownSize
    {
        public FlashController(CuttableFlash flash, long flashStart)
        {
            this.flash = flash;
            this.flashStart = flashStart;
        }

        public void Reset()
        {
        }

        public uint ReadDoubleWord(long offset)
        {
            // Always ready: the time that a flash takes is not played.
            return offset == Ready || offset == ReadyNext ? 1u : 0u;
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            switch(offset)
            {
            case Config:
                flash.CanWrite = (value & 3) == 1;
                flash.CanErase = (value & 3) == 2;
                break;
            case ErasePage:
                if(value < flashStart)
                {
                    this.Log(LogLevel.Error, "the program would be erased, at 0x{0:X}", value);
                    break;
                }
                flash.ErasePage(value - flashStart);
                break;
            default:
                this.Log(LogLevel.Error, "a register that is not played: 0x{0:X}", offset);
                break;
            }
        }

        public long Size => 0x1000;

        private readonly CuttableFlash flash;
        private readonly long flashStart;

        private const long Ready = 0x400;
        private const long ReadyNext = 0x408;
        private const long Config = 0x504;
        private const long ErasePage = 0x508;
    }
}
