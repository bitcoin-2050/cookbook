// The serial port of the nRF52840. In the one of Renode, a byte that comes between two transfers is lost, or written after the end of the
// last one. In the chip it waits for the next transfer (product specification, 6.34.2), and so it does here.

using Antmicro.Renode.Core;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals.UART
{
    public class WaitingSerialPort : NRF52840_UART, IDoubleWordPeripheral
    {
        public WaitingSerialPort(IMachine machine) : base(machine, true)
        {
        }

        public override void Reset()
        {
            bytesOfTheTransfer = 0;
            base.Reset();
        }

        public new void WriteDoubleWord(long offset, uint value)
        {
            base.WriteDoubleWord(offset, value);
            if(offset != StartReceiving || value != 1)
            {
                return;
            }
            bytesOfTheTransfer = base.ReadDoubleWord(TransferBytes);
            // Renode takes the first byte that waits when a transfer starts.
            while(bytesOfTheTransfer > 0 && Count > 0)
            {
                CharWritten();
            }
        }

        protected override void CharWritten()
        {
            if(bytesOfTheTransfer == 0)
            {
                return; // it waits
            }
            bytesOfTheTransfer--;
            base.CharWritten();
        }

        private uint bytesOfTheTransfer;

        private const long StartReceiving = 0x000;
        private const long TransferBytes = 0x538;
    }
}
