#!/bin/bash
# Picks hotspot radio settings from what the adapter supports and who is nearby.
#
#   radio-select.sh pick <phy-info> <scan> <band a|g|auto> <channel|0> <width|0>
#       prints: <band a|g> <channel> <width> <reason>
#   radio-select.sh capab <phy-info> <band a|g> <ht|vht>
#       prints the hostapd capability flags the adapter reports for that band
#   radio-select.sh security <phy-info>
#       prints: wpa2-wpa3 or wpa2
#
# <phy-info> is a file holding `iw phy <phy> info`, <scan> one holding `iw dev <if> scan`.
set -euo pipefail

pick() {
    awk -v want_band="$3" -v want_ch="$4" -v want_w="$5" '
    function overlap(a, b, c, d,    lo, hi) {
        lo = a > c ? a : c; hi = b < d ? b : d
        return hi > lo ? hi - lo : 0
    }
    function add_neighbour(    lo, hi) {
        if (!freq) return
        lo = freq - 10; hi = freq + 10
        if (sec == "above") hi = freq + 30
        if (sec == "below") lo = freq - 30
        if (vht80 && seg) { lo = 5000 + 5 * seg - 40; hi = lo + 80 }
        n++; nlo[n] = lo; nhi[n] = hi
        weight[n] = signal + 95 > 0 ? signal + 95 : 0
    }
    # Crowding of lo..hi: each neighbour weighted by signal and by the share it covers.
    function load(lo, hi,    i, total) {
        for (i = 1; i <= n; i++) total += weight[i] * overlap(lo, hi, nlo[i], nhi[i]) / (hi - lo)
        return total
    }
    # Lowest transmit power across a block, or -1 if any 20 MHz channel in it is not permitted.
    function block_power(first, width,    c, p) {
        p = 99
        for (c = first; c < first + width / 5; c += 4) {
            if (!(c in power)) return -1
            if (power[c] < p) p = power[c]
        }
        return p
    }
    # Best primary channel for a width; sets best_ch, best_load. A channel
    # given by the user is the only candidate.
    function best(band, width,    list, count, i, c, p, lo, l, score, low, top) {
        if (band == "g") list = "1 6 11"
        else if (width == 80) list = "36 149"
        else if (width == 40) list = "36 44 149 157"
        else list = "36 40 44 48 149 153 157 161"
        count = split(list, cand, " ")
        top = 0
        for (i = 1; i <= count; i++) {
            p = block_power(cand[i] + 0, band == "g" ? 20 : width)
            if (p > top) top = p
        }
        best_ch = 0
        for (i = 1; i <= count; i++) {
            c = cand[i] + 0
            p = block_power(c, band == "g" ? 20 : width)
            if (p < 0) continue
            lo = band == "g" ? 2397 + 5 * c : 4990 + 5 * c
            l = load(lo, lo + (band == "g" ? 20 : width))
            # A weaker block has to be less crowded by enough to make up for it.
            score = l + 2 * (top - p)
            if (!best_ch || score < low) { best_ch = c; low = score; best_load = l }
        }
        return best_ch
    }

    FNR == 1 { file++ }

    # iw phy info. Frequencies print as "5180 MHz" or "5180.0 MHz".
    file == 1 && /HT20\/HT40/ { ht40 = 1 }
    file == 1 && /VHT Capabilities/ { vht = 1 }
    file == 1 && $1 == "*" && $3 == "MHz" && $4 ~ /^\[[0-9]+\]$/ {
        if ($0 ~ /disabled|no IR|radar detection/) next
        ch = $4; gsub(/[^0-9]/, "", ch)
        dbm = 0
        if (match($0, /\([0-9.]+ dBm\)/)) dbm = substr($0, RSTART + 1) + 0
        # 6 GHz reuses these channel numbers and is not handled here.
        if ($2 + 0 < 5900) { power[ch + 0] = dbm; if ($2 + 0 > 5000) five = 1 }
    }

    # iw scan
    file == 2 && /^BSS / { add_neighbour(); freq = 0; signal = -100; sec = ""; vht80 = 0; seg = 0; in_vht = 0 }
    file == 2 && $1 == "freq:" { freq = int($2) }
    file == 2 && $1 == "signal:" { signal = $2 + 0 }
    file == 2 && /secondary channel offset:/ { sec = $NF }
    file == 2 && /VHT operation:/ { in_vht = 1 }
    file == 2 && in_vht && /\* channel width:/ { if ($4 + 0 >= 1) vht80 = 1 }
    file == 2 && in_vht && /center freq segment 1:/ { seg = $NF + 0; in_vht = 0 }

    END {
        add_neighbour()
        band = want_band
        if (want_ch > 0) band = want_ch > 14 ? "a" : "g"
        else if (band != "g") {
            # Speed first: 5 GHz whenever a channel there may host an access point.
            found = 0
            split("36 40 44 48 149 153 157 161", any, " ")
            for (i in any) if ((any[i] + 0) in power) found = 1
            if (found) band = "a"
            else { note = five || band == "a" ? "no usable 5 GHz channel, " : ""; band = "g" }
        }

        widest = 20
        if (band == "a" && ht40) widest = vht ? 80 : 40
        width = want_w > 0 ? want_w : widest

        if (want_ch > 0) {
            print band, want_ch, width, "channel set by you"
            exit
        }

        if (!best(band, width)) {
            # The requested width has no permitted block; try narrower ones.
            while (width > 20 && !best(band, width)) width /= 2
        }
        if (!best_ch) { print band, (band == "a" ? 36 : 6), 20, note "no permitted channel found"; exit }
        ch = best_ch; l = best_load

        # Give up width only when the narrower channel is clearly quieter.
        if (want_w == 0) {
            for (w = width / 2; band == "a" && w >= 20; w /= 2) {
                if (l > 20 && best(band, w) && best_load * 2 < l) { width = w; ch = best_ch; l = best_load }
            }
        }
        if (band == "g" && want_w == 0) width = 20

        why = n ? sprintf("least crowded of %d networks seen (load %d)", n, l) : "no networks seen"
        print band, ch, width, note why
    }
    ' "$1" "$2"
}

# The lines of one band in `iw phy info`: a = 5 GHz, g = 2.4 GHz.
band_section() {
    awk -v want="$2" '
    function flush() {
        if (want == "a" && text ~ /\* 5[0-9][0-9][0-9](\.[0-9]+)? MHz/) printf "%s", text
        if (want == "g" && text ~ /\* 24[0-9][0-9](\.[0-9]+)? MHz/) printf "%s", text
        text = ""
    }
    /^\tBand [0-9]+:/ { flush(); inside = 1 }
    /^\t[^\t]/ && !/^\tBand / { flush(); inside = 0 }
    inside { text = text $0 "\n" }
    END { flush() }
    ' "$1"
}

capab() {
    local section flags=""
    section=$(band_section "$1" "$2")
    has() { grep -qF -- "$1" <<<"$section"; }
    if [[ "$3" == "ht" ]]; then
        has "RX HT20 SGI" && flags+="[SHORT-GI-20]"
        has "RX HT40 SGI" && flags+="[SHORT-GI-40]"
        has "RX STBC 1-stream" && flags+="[RX-STBC1]"
        has "Max AMSDU length: 7935" && flags+="[MAX-AMSDU-7935]"
    elif [[ "$2" == "a" ]]; then
        has "Max MPDU length: 11454" && flags+="[MAX-MPDU-11454]"
        has "Max MPDU length: 7991" && flags+="[MAX-MPDU-7991]"
        has "short GI (80 MHz)" && flags+="[SHORT-GI-80]"
        has "+HTC-VHT" && flags+="[HTC-VHT]"
    fi
    echo "$flags"
}

# WPA3 needs protected management frames, which need the CMAC cipher.
security() {
    if grep -qF "(00-0f-ac:6)" "$1"; then echo "wpa2-wpa3"; else echo "wpa2"; fi
}

"$@"
