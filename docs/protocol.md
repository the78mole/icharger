# Protocol of the X series

What this library knows about the iCharger X6 and X12, and how it is known:

- **Document:** "iCharger MODBUS Protocol (V2.1)" by Junsi, written for the
  4010 DUO. The X12 uses the same layout with further fields at the end.
- **X12:** read from an X12 with the firmware 2.0.9 on 2026-12-27, and one test
  of the power supply on 2026-12-28 at 5 V and 1 A without a load.
- **DataExplorer:** facts from reading the source code of
  [DataExplorer](https://savannah.nongnu.org/projects/dataexplorer/). It is
  under the GPL, so no code was taken over.
- **Manual:** manual of the X6 (V1.0.3).
- **Assumed:** likely, but nobody has checked it.

No battery was charged or discharged with this library yet.

## USB

HID with 64 bytes per packet and no report IDs, vendor `0483`, product `5751`,
product name "Junsi X12 USB HID" (X12). An answer takes about 2 ms (X12).

| Byte | Content |
| --- | --- |
| 0 | Length including this byte |
| 1 | Type `30`. The document names others for log data. |
| 2 | Modbus function: `03`, `04` read up to 30 registers, `10` writes up to 28 |
| 3 and up | Modbus data, most significant byte first, no checksum |

Reading the device registers: `07 30 04 00 00 00 0C`. An error has the bit
`80` in the function: `04 30 84 02` means that the address does not exist (X12).
The bytes after the length are left over from earlier packets (X12).

Every program on the computer that has opened the charger gets all answers, and
a packet does not tell which request it answers. So only one program should talk
to the charger at a time. This library locks it: on Linux the device itself,
elsewhere a file in the folder for temporary files, which only works among
programs of the same user. Other programs do not know
that lock.

## Data types

Registers have 16 bits. The charger keeps its data with the least significant
byte first and without gaps, so a field of a program may start in the middle
of a register. Values with 32 bits have the lower register first, seen in the
capacity of a program (X12).

## Device, function 04, from 0x0000

| Register | Content |
| --- | --- |
| 0 | Device ID, 164 for the X12 (X12). The one of the X6 is not known. |
| 1 to 6 | Serial number as text |
| 7 | Firmware, 2009 for 2.0.9 |
| 8 | Hardware |
| 9, 10 | Length of the system settings (156) and of a program (192) in bytes |
| 11 | State: bit 0 running, 1 error, 2 control status, 3 run status, 4 dialog, 5 cell voltage, 6 balancing |

The X12 has 12 registers here, the 4010 DUO one more for its second output.

## Output, function 04, from 0x0100

| Register | Content | Unit |
| --- | --- | --- |
| 0, 1 | Timestamp since the start | ms, in steps of 1000 (X12) |
| 2, 3 | Power | not used here, unit unknown |
| 4 | Current, with sign | 10 mA (assumed, as in the programs) |
| 5 | Input voltage | mV (X12) |
| 6 | Output voltage | mV (X12) |
| 7, 8 | Charge, with sign | mAh (assumed) |
| 9, 10 | Internal and external temperature | 0.1 °C or °F, as set (X12) |
| 11 to 26 | Cell voltages | mV (assumed) |
| 27 to 34 | Balancing, one byte per cell | |
| 35 to 50 | Resistance of the cells | 0.1 mΩ (assumed) |
| 51, 52 | Resistance of all cells and of the cable | 0.1 mΩ (assumed) |
| 53 | Cycles | |
| 54, 55 | Control status, run status | codes without a description |
| 56 | Error, see below | |
| 57 | Number of the dialog | |

The X12 has 12 cells and fills the places for the cells 13 to 16 with 3904.

The upper byte of the error is its number in the manual, the lower one is not
described. "03XX" is `0303`, "11XX" is `0Bxx`. The X12 showed "Output Overvoltage" while
it reported `0400`. An error stays after its cause is gone, together with its
bit in the state and the message on the display. A new start does not clear it
either: `0500` was reported during a whole run of the power supply (X12).

## Orders, function 10, from 0x8000

| Register | Content |
| --- | --- |
| 0x8000 | Operation: 0 charge, 1 storage, 2 discharge, 3 cycle, 4 balance |
| 0x8001 | Slot of the program |
| 0x8002 | Output, 0 for the X series |
| 0x8003 | `55AA` unlocks the order |
| 0x8004 | Order: 0 stop, 1 run, 2 modify, 3 save system settings, 4 save list of programs, 5 save program, 6 and 7 log data on and off, 8 and 9 answer a dialog with yes or no |
| 0x8005 | Limit of the current for "modify", unit assumed as 10 mA |
| 0x8006 | Limit of the voltage for "modify", unit assumed as mV |

- **Start:** one write from 0x8000 with operation, slot, 0, `55AA`, 1
  (DataExplorer, X12).
- **Stop:** one write from 0x8002 with 0, `55AA`, 0 (DataExplorer, X12). The state
  reported the end after about 0.2 s (X12).
- **Read a program:** write its slot to 0x8001, then read it from 0x8C00.
  0x8001 can be read back (X12).
- **Store a program:** select its slot with 0x8001, write all registers from
  0x8C00, then one write from 0x8003 with `55AA`, 5 (DataExplorer, X12). With one
  write from 0x8001 with slot, 0, `55AA`, 5, the X12 confirmed everything but
  stored nothing (X12). Selecting another program and then this one again loads
  what is stored (assumed). DataExplorer refuses to change the programs 0 to 9,
  which are built in, but it works (X12, slot 9).
- **Lock again:** the charger keeps `55AA` and the order after it was carried
  out (X12), so write 0 to 0x8003 afterwards (DataExplorer).
- **Power supply:** the operation "charge" with a program of the type "Power"
  (DataExplorer). The same order with a program for a battery charges, so the
  type decides everything.

**Power supply without a load (X12, 5 V, 1 A):** the voltage starts to rise about
1 s after the start and reaches 5 V after about 2.5 s without going above it.
The run status was 2, 45 and then 46, the control status rose during the ramp.
After the stop, the run status is 1 and the voltage falls slowly by itself: 3.4 V
after 5 s, below 0.1 V after about a minute. So "stopped" does not mean that
there is no voltage at the output.

No sign was found that the charger stops by itself when USB is lost.

## System settings, function 03, from 0x8400

Only read them. An X6 is reported to have ended in a restart loop after a
write (DataExplorer).

| Register | Content | Unit |
| --- | --- | --- |
| 0 | Unit of temperatures: 0 °C, 1 °F | |
| 23 | Lowest input voltage | 0.1 V (X12) |
| 24 | Highest input current | 0.1 A (X12) |
| 25 | Highest input power | W (X12) |

## List of programs, function 03, from 0x8800

The first register is the number of programs, then one byte per slot in the
order of the display. `FF` is empty, `FE` hidden. The X12 has 17 registers,
which is room for 32 slots.

## Program, function 03, from 0x8C00

96 registers. The offsets are in bytes.

| Offset | Content | Unit |
| --- | --- | --- |
| 0 | Use: `FFFF` empty, `55AA` made by the user, 0 built in | |
| 2 to 39 | Name | |
| 40 | Capacity, 32 bits | mAh (X12) |
| 53 | Allowed operations: bit 0 charge, 2 storage, 3 discharge, 4 cycle, 5 balance. The X12 sets all bits in every program (X12), so the library also goes by the chemistry (assumed from the manual). | |
| 59 | One more after a start, probably a counter (X12) | |
| 61 | Type, see below | |
| 62, 63, 64 | Cells for lithium, NiMH and NiCd, lead. 0: found by the charger (assumed) | |
| 98, 100 | Charge current, discharge current | 10 mA (X12) |
| 165 | Cells for NiZn | |
| 185 | Voltage of the power supply | mV (DataExplorer, X12) |
| 187 | Current of the power supply | 10 mA (DataExplorer, X12) |
| 189 | Power supply: bit 0 lock, 1 auto start, 2 live update | (DataExplorer) |

Type and offsets of the voltages per cell in mV (X12: each type was read from
the program with that name, the voltages match the defaults in the manual):

| Type | Chemistry | Charge | Storage | Discharge |
| --- | --- | --- | --- | --- |
| 0 | LiPo | 80 | 86 | 92 |
| 1 | LiIon | 82 | 88 | 94 |
| 2 | LiFe | 84 | 90 | 96 |
| 3 | LiHV | 166 | 168 | 170 |
| 4 | LTO | 172 | 174 | 176 |
| 5, 6 | NiMH, NiCd | | | 120, used by the charger only |
| 7 | NiZn | 161 | | 163 |
| 8 | Lead | 122 | | 124, used by the charger only |
| 9 | Power supply | | | |
| 10 | User, a lithium battery with free voltages | 178 | 180 | 182 |

## What is still to be found out

- Whether charging, discharging and balancing a battery work as described.
- Whether selecting a program over USB changes what a start on the charger
  itself uses. The library leaves the last program it read selected.
- The signs and units marked as assumed.
- Whether "modify" or "live update" changes a running power supply.
- Whether the power supply also takes up current.
- The device ID of the X6.
- What the run status and the control status mean.
