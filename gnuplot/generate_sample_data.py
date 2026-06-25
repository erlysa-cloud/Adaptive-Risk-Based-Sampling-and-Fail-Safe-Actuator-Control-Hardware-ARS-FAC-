import random
import sys
import os

ADC_MIN = 0
ADC_MAX = 1200

MODE_MAP = {
    "NORMAL":  (2000, 20,  "GREEN",     "OFF"),
    "WARNING": (1000, 60,  "YELLOW",    "OFF"),
    "DANGER":  (500,  100, "RED",       "ON"),
    "FAULT":   (100,  100, "RED_BLINK", "ON"),
}

def risk(adc):
    r = ((adc - ADC_MIN) / (ADC_MAX - ADC_MIN)) * 100.0
    return max(0.0, min(100.0, r))

def classify(r):
    if r < 20:
        return "NORMAL"
    if r < 50:
        return "WARNING"
    return "DANGER"

out = sys.argv[1] if len(sys.argv) > 1 else "logs/sensor_log.csv"
os.makedirs(os.path.dirname(out), exist_ok=True)

scenario = [
    (30, 100),
    (20, 350),
    (15, 700),
    (20, 1100),
    (15, 800),
    (20, 300),
    (25, 80),
]

steps = []
for dur, target in scenario:
    for _ in range(dur):
        steps.append(target)

with open(out, "w") as f:
    f.write("T_MS,ADC_RAW,RISK_VALUE,MODE,INTERVAL_MS,FAN_PWM,LED,BUZZER,ERR\n")
    t = 0
    adc = 80
    for target in steps:
        adc += (target - adc) * 0.15 + random.randint(-30, 30)
        adc = max(0, min(4089, int(adc)))
        rv = risk(adc)
        mode = classify(rv)
        iv, fan, led, buz = MODE_MAP[mode]
        f.write(f"{t},{adc},{rv:.2f},{mode},{iv},{fan},{led},{buz},NONE\n")
        t += iv
    for _ in range(10):
        f.write(f"{t},4090,100.00,FAULT,100,100,RED_BLINK,ON,ERR_SENSOR_INVALID\n")
        t += 100

print(f"OK: {out}")