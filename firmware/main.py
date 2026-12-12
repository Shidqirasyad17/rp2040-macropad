import machine
import sh1106
import time
import framebuf
import sys
import uselect
import json

poller = uselect.poll()
poller.register(sys.stdin, uselect.POLLIN)

#oled setup
i2c = machine.I2C(0, scl=machine.Pin(1), sda=machine.Pin(0), freq=1000000)
oled = sh1106.SH1106_I2C(128, 64, i2c, None, 0x3c, rotate = 180)

#encoder setup
enc1_a = machine.Pin(2, machine.Pin.IN, machine.Pin.PULL_UP)
enc1_b = machine.Pin(3, machine.Pin.IN, machine.Pin.PULL_UP)
enc1_sw = machine.Pin(4, machine.Pin.IN, machine.Pin.PULL_UP)
enc2_a = machine.Pin(5, machine.Pin.IN, machine.Pin.PULL_UP)
enc2_b = machine.Pin(6, machine.Pin.IN, machine.Pin.PULL_UP)
enc2_sw = machine.Pin(7, machine.Pin.IN, machine.Pin.PULL_UP)

#switch matrix
rows = [
    machine.Pin(9, machine.Pin.OUT),
    machine.Pin(10, machine.Pin.OUT),
    machine.Pin(11, machine.Pin.OUT),
]
cols = [
    machine.Pin(12, machine.Pin.IN, machine.Pin.PULL_UP),
    machine.Pin(13, machine.Pin.IN, machine.Pin.PULL_UP),
    machine.Pin(14, machine.Pin.IN, machine.Pin.PULL_UP),
]

last_buttons = "None"

for r in rows:
    r.value(1)

def scan_matrix():
    state = []
    for row in rows:
        row.value(0)
        time.sleep_us(10)
        state.append([col.value() for col in cols])
        row.value(1)
    return state

prev_keys = scan_matrix()

def read_matrix():
    global prev_keys, last_buttons, current_mode, last_action_time, last_action_desc
    for r_idx, row in enumerate(rows):
        row.value(0)
        time.sleep_us(10)
        for c_idx, col in enumerate(cols):
            val = col.value()
            if val != prev_keys[r_idx][c_idx]:
                btn_num = r_idx * 3 + c_idx
                if val == 0:
                     last_buttons = "Btn: {}".format(btn_num)
                     print('{{"button": {}, "type": "press"}}'.format(btn_num))
                     current_mode = "ACTIVE"
                     last_action_time = time.ticks_ms()
                     last_action_desc = last_buttons
                     draw_active_screen()
                else:
                    last_buttons = "None"
                    print('{{"button": {}, "type": "release"}}'.format(btn_num))
                    current_mode = "ACTIVE"
                    last_action_time = time.ticks_ms()
                    last_action_desc = last_buttons
                    draw_active_screen()
                prev_keys[r_idx][c_idx] = val
        row.value(1)

#state encoder

enc1_last = enc1_a.value()
enc2_last = enc2_a.value()
enc1_sw_last = 1
enc2_sw_last = 1
enc1_count = 0
enc2_count = 0
last_event = "-"
need_redraw = False
last_oled_update = 0

#animasi booting
try:
    animation_file = open("animation.bin", "rb")
except OSError:
    animation_file = None

def play_animation():
    if animation_file is None:
        return
    animation_file.seek(0)
    while True:
        data = animation_file.read(1056)
        if len(data) != 1056:
            break
        for page in range(8):
           oled.write_cmd(0xB0 + page)
           oled.write_cmd(0x02)
           oled.write_cmd(0x10)
           oled.write_data(data[page * 132: page * 132 + 128])
        time.sleep_ms(83)
    animation_file.seek(0)

#mode dan timer
current_mode = "STANDBY" 
last_action_time = time.ticks_ms()
STANDBY_TIMEOUT_MS = 5000

#data dummy
time_str = "20:42"
day_str = "Monday"
date_str = "20 Jul 2026"
cpu_temp = 52
ram_usage = 60

active_profile = "MEDIA"
last_action_desc = "MACROPAD READY"

MEDIUM_FONT = {
    '0': (6, 9, 9, 9, 9, 6), '1': (4, 12, 4, 4, 4, 14), '2': (14, 1, 6, 8, 8, 15),
    '3': (14, 1, 6, 1, 1, 14), '4': (9, 9, 15, 1, 1, 1), '5': (15, 8, 14, 1, 1, 14),
    '6': (6, 8, 14, 9, 9, 6), '7': (15, 1, 2, 4, 4, 4), '8': (6, 9, 6, 9, 9, 6),
    '9': (6, 9, 9, 7, 1, 6), 'C': (6, 9, 8, 8, 9, 6), 'P': (14, 9, 9, 14, 8, 8),
    'U': (9, 9, 9, 9, 9, 6), ':': (0, 4, 0, 4, 0, 0), 'R': (14, 9, 9, 14, 10, 9),
    'A': (6, 9, 9, 15, 9, 9), 'M': (9, 15, 15, 9, 9, 9), '%': (9, 2, 4, 8, 9, 0),
    '°': (6, 9, 6, 0, 0, 0), ' ': (0, 0, 0, 0, 0, 0), 'X': (9, 9, 6, 6, 9, 9),
    'O': (6, 9, 9, 9, 9, 6), 'N': (9, 13, 11, 9, 9, 9), '-': (0, 0, 15, 0, 0, 0),
    'L': (8, 8, 8, 8, 8, 15), 'B': (14, 9, 14, 9, 9, 14), 'S': (7, 8, 6, 1, 1, 14),
    'D': (14, 9, 9, 9, 9, 14)
}

def draw_text_medium(text, start_x, start_y):
    for i, char in enumerate(text.upper()):
        glyph = MEDIUM_FONT.get(char, MEDIUM_FONT[' '])
        cx = start_x + (i * 5)
        for row in range(6):
            val = glyph[row]
            for col in range(4):
                if val & (1 << (3 - col)):
                    oled.pixel(cx + col, start_y + row, 1)

def draw_text_large(text, start_x, start_y):
    buf = bytearray(8)
    fb = framebuf.FrameBuffer(buf, 8, 8, framebuf.MONO_HLSB)
    for i, char in enumerate(text):
        fb.fill(0)
        fb.text(char, 0, 0)
        cx = start_x + (i * 24)
        for y in range(8):
            for x in range(8):
                if fb.pixel(x, y):
                    oled.rect(cx + x * 3, start_y + y * 3, 3, 3, 1)

def draw_standby_screen():
    oled.fill(0)
    draw_text_medium("AXON MACROPAD", 31, 2)
    oled.rect(0, 9, 128, 1, 1)

    #jam tanggal
    clean_time = time_str.strip()
    start_x = (128 - (len(clean_time) * 24)) // 2
    draw_text_large(clean_time, start_x, 12)
    date_text = "{}, {}".format(day_str[:3], date_str[:6].strip())
    start_date_x = (128 - (len(date_text) * 8)) // 2
    oled.text(date_text, start_date_x, 37)
    oled.rect(0, 46, 128, 1, 1)

    #cpu dan ram
    sys_text = "CPU:{}% RAM:{}%".format(cpu_temp, ram_usage)
    start_sys_x = (128 - (len(sys_text) * 5)) // 2
    draw_text_medium(sys_text, start_sys_x, 51)

    oled.show()

def draw_active_screen():
    oled.fill(0)

    #profile dan mini jam
    header_text = "{:<7} [{}]".format(active_profile[:7], time_str.strip())
    oled.text(header_text, 0, 0)
    oled.rect(0, 10, 128, 1, 1)

    #body
    desc = str(last_action_desc)[:16]
    start_body_x = max(0, (128 - (len(desc) * 8)) // 2)
    oled.text(desc, start_body_x, 24)

    #footer
    oled.rect(0, 42, 128, 1, 1)
    enc_text = "E1:{} | E2:{}".format(enc1_count, enc2_count)
    start_enc_x = max(0, (128 - (len(enc_text) * 8)) // 2)
    oled.text(enc_text, start_enc_x, 48)

    oled.show()

#tampilan oled
def update_oled():
    oled.fill(0)
    oled.text("Axon Macropad", 12, 0)
    oled.rect(0, 12, 128, 1, 1)
    oled.text("Encoder 1: {}".format(enc1_count), 0, 16)
    oled.text("Encoder 2: {}".format(enc2_count), 0, 26)
    oled.rect(0, 42, 128, 1, 1)
    oled.text(str(last_buttons), 0, 46)
    oled.show()

def enc1_irq(pin):
    global enc1_last, enc1_count, last_action_time, current_mode, last_action_desc, need_redraw
    a = enc1_a.value()
    if a != enc1_last:
        if enc1_b.value() != a:
            enc1_count += 1
            print('{"encoder":0, "type": "cw"}')
            last_action_desc = "ENC1 CW"
        else:
            enc1_count -= 1
            print('{"encoder":0, "type": "ccw"}')
            last_action_desc = "ENC1 CCW"
        enc1_last = a
        current_mode = "ACTIVE"
        last_action_time = time.ticks_ms()
        need_redraw = True

def enc2_irq(pin):
    global enc2_last, enc2_count, last_action_time, current_mode, last_action_desc, need_redraw
    a = enc2_a.value()
    if a != enc2_last:
        if enc2_b.value() != a:
            enc2_count += 1
            print('{"encoder":1, "type": "cw"}')
            last_action_desc = "ENC2 CW"
        else:
            enc2_count -= 1
            print('{"encoder": 1, "type": "ccw"}')
            last_action_desc = "ENC2 CCW"
        enc2_last = a
        current_mode = "ACTIVE"
        last_action_time = time.ticks_ms()
        need_redraw = True

enc1_a.irq(trigger=machine.Pin.IRQ_RISING | machine.Pin.IRQ_FALLING, handler=enc1_irq)
enc2_a.irq(trigger=machine.Pin.IRQ_RISING | machine.Pin.IRQ_FALLING, handler=enc2_irq)

def check_serial_input():
    global time_str, day_str, date_str, cpu_temp, ram_usage, active_profile, last_action_desc, current_mode, last_action_time, last_oled_update
    if poller.poll(0):
        line = sys.stdin.readline()
        if line:
            try:
                data = json.loads(line.strip())
                msg_type = data.get("type")
                if msg_type == "sys_info":
                    if "time" in data: time_str = data["time"]
                    if "day" in data: day_str = data["day"]
                    if "date" in data: date_str = data["date"]
                    if "cpu" in data: cpu_temp = data["cpu"]
                    if "ram" in data: ram_usage = data["ram"]
                    if current_mode == "STANDBY":
                        draw_standby_screen()
                elif msg_type == "action":
                    if "name" in data: last_action_desc = data["name"]
                    if "profile" in data: active_profile = data["profile"]
                    current_mode = "ACTIVE"
                    last_action_time = time.ticks_ms()

                    if time.ticks_diff(time.ticks_ms(), last_oled_update) > 100: 
                        draw_active_screen()
                        last_oled_update = time.ticks_ms()
                elif msg_type == "reset":
                    machine.reset()
            except Exception:
                pass

#boot
play_animation()
draw_standby_screen()
print("Axon Macropad ready!")

#main loop
while True :
    check_serial_input()

    if current_mode == "ACTIVE" and time.ticks_diff(time.ticks_ms(), last_action_time) > STANDBY_TIMEOUT_MS:

        current_mode = "STANDBY"
        draw_standby_screen()

    if need_redraw:
        draw_active_screen()
        need_redraw = False
    #scanning matrix
    read_matrix()

    #enc11 1 switch
    sw1 = enc1_sw.value()
    if sw1 != enc1_sw_last:
        if sw1 == 0:
            last_event = "ENC1 CLICK"
            print('{"encoder": 0, "type": "click"}')
            current_mode = "ACTIVE"
            last_action_time = time.ticks_ms()
            last_action_desc = last_event
            draw_active_screen()
        enc1_sw_last = sw1
    
    #enc11 2 switch
    sw2 = enc2_sw.value()
    if sw2 != enc2_sw_last:
        if sw2 == 0:
            last_event = "ENC2 CLICK" 
            print('{"encoder": 1, "type": "click"}')
            current_mode = "ACTIVE"
            last_action_time = time.ticks_ms()
            last_action_desc = last_event
            draw_active_screen()
        enc2_sw_last = sw2
    
    time.sleep_ms(1)
