#!/bin/bash

iconv -f UTF-8 -t CP437 slacker.nfo > slacker-cp437.nfo || exit 1

if iconv -f CP437 -t UTF-8 slacker-cp437.nfo | cmp - slacker.nfo; then
    echo "NFO verified successfully."
    cat slacker-cp437.nfo > ../slacker.nfo
else
    echo "ERROR: NFO verification failed!"
    rm -f slacker-cp437.nfo
    exit 1
fi
