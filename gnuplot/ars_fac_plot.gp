# ============================================================
# ARS-FAC ESP32-S3 MQ-2 Sensor Log Visualizer
# GNUplot Script
#
# Format CSV Input (output serial ESP32-S3):
#   T_MS,ADC_RAW,RISK_VALUE,MODE,INTERVAL_MS,FAN_PWM,LED,BUZZER,ERR
#   Col:  1      2         3          4     5            6       7   8     9
#
# Cara pakai lokal:
#   gnuplot tools/gnuplot/ars_fac_plot.gp
#
# Cara pakai CI (GitHub Actions) - data CSV dikirim via arg:
#   gnuplot -e "DATA='logs/sensor_log.csv'" tools/gnuplot/ars_fac_plot.gp
#
# Output: ars_fac_dashboard.png
# ============================================================

# ----------------------------------------------------------
# FILE DATA - bisa di-override dari CLI dengan -e "DATA='...'"
# ----------------------------------------------------------
if (!exists("DATA")) DATA = "logs/sensor_log.csv"
if (!exists("OUTFILE")) OUTFILE = "ars_fac_dashboard.png"

# ----------------------------------------------------------
# KONFIGURASI OUTPUT PNG
# ----------------------------------------------------------
set terminal pngcairo enhanced font "Arial,10" size 1200,900 background "#1a1a2e"
set output OUTFILE

# ----------------------------------------------------------
# SEPARATOR CSV
# ----------------------------------------------------------
set datafile separator ","

# ----------------------------------------------------------
# FUNGSI KONVERSI MODE STRING -> ANGKA
# NORMAL=1, WARNING=2, DANGER=3, FAULT=4
# ----------------------------------------------------------
mode_num(s) = (s eq "NORMAL")  ? 1 : \
              (s eq "WARNING") ? 2 : \
              (s eq "DANGER")  ? 3 : 4

# ----------------------------------------------------------
# PALET WARNA TEMA GELAP
# ----------------------------------------------------------
C_GREEN  = "#00ff88"
C_YELLOW = "#ffd700"
C_RED    = "#ff4757"
C_BLUE   = "#00b4d8"
C_ORANGE = "#ff8c00"
C_PURPLE = "#c77dff"
C_GRID   = "#2d3561"
C_TEXT   = "#e0e0e0"
C_WHITE  = "#ffffff"

# ----------------------------------------------------------
# LAYOUT: 4 PANEL (2x2)
# ----------------------------------------------------------
set multiplot layout 2,2 \
    title "ARS-FAC — MQ-2 Gas Sensor Dashboard (ESP32-S3 + Rust)" \
    font "Arial Bold,14" textcolor rgb C_WHITE

set tmargin 3
set bmargin 3
set lmargin 12
set rmargin 4

# Style global
set grid xtics ytics ls 0 lc rgb C_GRID lw 0.5
set border lc rgb C_GRID
set tics textcolor rgb C_TEXT
set key textcolor rgb C_TEXT
set key box lc rgb C_GRID
set key top left

# ============================================================
# PANEL 1 — ADC Raw & Risk Value vs Waktu
# ============================================================
set title "ADC Raw & Risk Value vs Waktu" textcolor rgb C_WHITE font "Arial Bold,11"
set xlabel "Waktu (ms)" textcolor rgb C_TEXT
set ylabel "ADC Raw (counts)" textcolor rgb C_TEXT
set y2label "Risk Value (%)" textcolor rgb C_TEXT

set ytics nomirror
set y2tics
set yrange [0:1400]
set y2range [0:120]

# Background zona risiko
set object 1 rect from graph 0, second 0  to graph 1, second 20  fc rgb "#003319" fs solid 0.3 noborder behind
set object 2 rect from graph 0, second 20 to graph 1, second 50  fc rgb "#332b00" fs solid 0.3 noborder behind
set object 3 rect from graph 0, second 50 to graph 1, second 100 fc rgb "#330000" fs solid 0.3 noborder behind

set label 1 "NORMAL"  at graph 0.01, second 10 textcolor rgb C_GREEN  font "Arial,8"
set label 2 "WARNING" at graph 0.01, second 35 textcolor rgb C_YELLOW font "Arial,8"
set label 3 "DANGER"  at graph 0.01, second 75 textcolor rgb C_RED    font "Arial,8"

plot DATA using 1:2 every 1::1 with lines lc rgb C_BLUE   lw 1.5 title "ADC Raw"      axes x1y1, \
     DATA using 1:3 every 1::1 with lines lc rgb C_ORANGE lw 2.0 title "Risk Value %"  axes x1y2

unset object 1
unset object 2
unset object 3
unset label 1
unset label 2
unset label 3
unset y2tics
unset y2label
set ytics mirror

# ============================================================
# PANEL 2 — Mode Operasi vs Waktu
# ============================================================
set title "Mode Operasi vs Waktu" textcolor rgb C_WHITE font "Arial Bold,11"
set xlabel "Waktu (ms)" textcolor rgb C_TEXT
set ylabel "Mode"       textcolor rgb C_TEXT

set yrange [0.5:4.5]
set ytics ("NORMAL" 1, "WARNING" 2, "DANGER" 3, "FAULT" 4) textcolor rgb C_TEXT

plot DATA using 1:(mode_num(strcol(4))) every 1::1 \
         with steps lw 3 lc rgb C_PURPLE notitle, \
     DATA using 1:(mode_num(strcol(4))) every 1::1 \
         with points pt 7 ps 0.8 lc rgb C_PURPLE title "Mode"

# ============================================================
# PANEL 3 — Fan PWM % vs Waktu
# ============================================================
set title "Fan PWM (%) vs Waktu" textcolor rgb C_WHITE font "Arial Bold,11"
set xlabel "Waktu (ms)"  textcolor rgb C_TEXT
set ylabel "Fan PWM (%)" textcolor rgb C_TEXT

set yrange [0:115]
set ytics auto mirror textcolor rgb C_TEXT

set object 4 rect from graph 0, 0  to graph 1, 20  fc rgb "#003319" fs solid 0.2 noborder behind
set object 5 rect from graph 0, 20 to graph 1, 60  fc rgb "#332b00" fs solid 0.2 noborder behind
set object 6 rect from graph 0, 60 to graph 1, 100 fc rgb "#330000" fs solid 0.2 noborder behind

plot DATA using 1:6 every 1::1 \
         with fillsteps lc rgb C_GREEN lw 2 fillcolor rgb "#003322" title "Fan PWM %"

unset object 4
unset object 5
unset object 6

# ============================================================
# PANEL 4 — Distribusi Mode (Bar Chart)
# ============================================================
set title "Distribusi Mode Operasi" textcolor rgb C_WHITE font "Arial Bold,11"
set xlabel "Mode"          textcolor rgb C_TEXT
set ylabel "Jumlah Sampel" textcolor rgb C_TEXT

set xrange [0.5:4.5]
set yrange [0:*]
set xtics ("NORMAL" 1, "WARNING" 2, "DANGER" 3, "FAULT" 4) textcolor rgb C_TEXT
set ytics auto
set boxwidth 0.6
set style fill solid 0.85 border -1

plot DATA using (mode_num(strcol(4))):(1) every 1::1 \
         smooth freq \
         with boxes lc rgb C_PURPLE title ""

unset multiplot