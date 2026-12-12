# Driver SH1106 Mini - Simpan dengan nama sh1106.py di RP2040
from micropython import const

class SH1106_I2C:
    def __init__(self, width, height, i2c, address=0x3c):
        self.i2c = i2c
        self.addr = address
        self.width = width
        self.height = height
        self.pages = self.height // 8
        self.buffer = bytearray(self.pages * self.width)
        self.init_display()

    def write_cmd(self, cmd):
        self.i2c.writeto(self.addr, bytearray([0x00, cmd]))

    def init_display(self):
        for cmd in [0xAE, 0x02, 0x10, 0x40, 0x81, 0xCF, 0xA1, 0xA6, 0xA8, 0x3F,
                    0xD3, 0x00, 0xD5, 0x80, 0xD9, 0xF1, 0xDA, 0x12, 0xDB, 0x40,
                    0x8D, 0x14, 0xAF]:
            self.write_cmd(cmd)
        self.fill(0)
        self.show()

    def fill(self, val):
        for i in range(len(self.buffer)):
            self.buffer[i] = 0xFF if val else 0x00

    def text(self, string, x, y, col=1):
        pass

    def show(self):
        for page in range(self.pages):
            self.write_cmd(0xB0 + page)
            self.write_cmd(0x02) # Ini dia kunci anti-semutnya bray!
            self.write_cmd(0x10)
            self.i2c.writeto(self.addr, bytearray([0x40]) + self.buffer[page*self.width:(page+1)*self.width])
