#!/bin/bash
# Tests for radio-select.sh. Run from anywhere: bash access_point/test-radio-select.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
sel="$here/radio-select.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failed=0

# phy <flags for 5 GHz channels> [frequency suffix]
phy() {
    local flag="$1" dec="${2-.0}" f
    printf 'Wiphy phy1\n\tSupported Ciphers:\n\t\t* CMAC (00-0f-ac:6)\n'
    printf '\tBand 1:\n\t\tCapabilities: 0x196e\n\t\t\tHT20/HT40\n\t\t\tRX HT20 SGI\n\t\tFrequencies:\n'
    for f in 2412:1 2437:6 2462:11; do
        printf '\t\t\t* %s%s MHz [%s] (20.0 dBm)\n' "${f%:*}" "$dec" "${f#*:}"
    done
    printf '\tBand 2:\n\t\tCapabilities: 0x196e\n\t\t\tHT20/HT40\n\t\t\tRX HT40 SGI\n'
    printf '\t\tVHT Capabilities (0x03d07122):\n\t\t\tMax MPDU length: 11454\n\t\t\tshort GI (80 MHz)\n\t\tFrequencies:\n'
    for f in 36 40 44 48; do
        printf '\t\t\t* %s%s MHz [%s] (23.0 dBm)%s\n' $((5000 + 5 * f)) "$dec" "$f" "$flag"
    done
    printf '\t\t\t* 5260%s MHz [52] (20.0 dBm) (radar detection)\n' "$dec"
    for f in 149 153 157 161; do
        printf '\t\t\t* %s%s MHz [%s] (13.0 dBm)%s\n' $((5000 + 5 * f)) "$dec" "$f" "$flag"
    done
    printf '\tSupported commands:\n\t\t * start_ap\n'
}

# neighbour <freq> <signal> [80 MHz centre index]
neighbour() {
    printf 'BSS 00:00:00:00:00:01(on wlan0)\n\tfreq: %s\n\tsignal: %s.00 dBm\n' "$1" "$2"
    if [[ -n "${3-}" ]]; then
        printf '\tHT operation:\n\t\t * secondary channel offset: above\n'
        printf '\tVHT operation:\n\t\t * channel width: 1 (80 MHz)\n\t\t * center freq segment 1: %s\n' "$3"
    fi
}

# check <name> <expected "band channel width"> <band> <channel> <width>
check() {
    local got
    got=$(bash "$sel" pick "$tmp/phy" "$tmp/scan" "$3" "$4" "$5" | cut -d' ' -f1-3)
    if [[ "$got" == "$2" ]]; then
        echo "ok   $1"
    else
        echo "FAIL $1: expected '$2', got '$got'"
        failed=1
    fi
}

same() {
    if [[ "$2" == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$3'"; failed=1; fi
}

phy "" >"$tmp/phy"
: >"$tmp/scan"
check "empty scan uses 36 at 80 MHz" "a 36 80" auto 0 0

neighbour 5180 -80 42 >"$tmp/scan"
check "weak neighbour does not beat the stronger block" "a 36 80" auto 0 0

{ neighbour 5180 -45 42; neighbour 5220 -50 42; } >"$tmp/scan"
check "crowded 36 block moves to 149" "a 149 80" auto 0 0

{ neighbour 5180 -40; neighbour 5200 -40; neighbour 5765 -40; neighbour 5805 -40; } >"$tmp/scan"
check "clearly quieter narrow channel wins over width" "a 44 40" auto 0 0

check "a width you set is kept" "a 36 80" auto 0 80
check "a channel you set is kept" "a 44 80" auto 44 0

{ neighbour 2412 -40; neighbour 2437 -50; } >"$tmp/scan"
check "2.4 GHz picks the free channel" "g 11 20" g 0 0

phy " (no IR)" >"$tmp/phy"
: >"$tmp/scan"
check "no-IR 5 GHz falls back to 2.4 GHz, radar channels unused" "g 1 20" auto 0 0

phy "" "" >"$tmp/phy"
check "frequencies without a decimal parse" "a 36 80" auto 0 0

same "HT flags come from the chosen band" "[SHORT-GI-40]" "$(bash "$sel" capab "$tmp/phy" a ht)"
same "VHT flags" "[MAX-MPDU-11454][SHORT-GI-80]" "$(bash "$sel" capab "$tmp/phy" a vht)"
same "CMAC allows WPA3 mixed" "wpa2-wpa3" "$(bash "$sel" security "$tmp/phy")"
: >"$tmp/nocmac"
same "no CMAC stays WPA2" "wpa2" "$(bash "$sel" security "$tmp/nocmac")"

exit "$failed"
