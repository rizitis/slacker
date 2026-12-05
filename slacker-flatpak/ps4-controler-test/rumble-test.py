#!/usr/bin/env python3
# Send one rumble to a gamepad through the kernel driver (no Steam).
# Usage: python3 rumble-test.py /dev/input/eventN
import fcntl, os, struct, sys, time

dev = sys.argv[1] if len(sys.argv) > 1 else "/dev/input/event22"

EV_FF = 0x15
FF_RUMBLE = 0x50
EVIOCSFF = 0x40304580      # _IOW('E', 0x80, struct ff_effect), 48 bytes on x86_64
EVIOCRMFF = 0x40044581     # _IOW('E', 0x81, int)

# struct ff_effect: type, id, direction, trigger(button, interval),
# replay(length ms, delay ms), 2 bytes padding, then the union (32 bytes);
# for rumble the union starts with strong and weak magnitude.
effect = bytearray(struct.pack("<HhHHHHH2xHH28x",
                               FF_RUMBLE, -1, 0, 0, 0, 1000, 0,
                               0xC000, 0xC000))

fd = os.open(dev, os.O_RDWR)
try:
    fcntl.ioctl(fd, EVIOCSFF, effect, True)
    eid = struct.unpack_from("<h", effect, 2)[0]
    print(f"{dev}: effect {eid} uploaded, playing 1 second")
    # struct input_event: timeval (16 bytes), type, code, value
    os.write(fd, struct.pack("<qqHHi", 0, 0, EV_FF, eid, 1))
    time.sleep(1.2)
    fcntl.ioctl(fd, EVIOCRMFF, eid)
finally:
    os.close(fd)
