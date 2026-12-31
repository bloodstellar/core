#!/bin/sh
# get.sh ARCHIVE REMOTE LOCAL: takes a file out of an archive that has all of them in one folder
cp "$1/$(basename "$2")" "$3"
