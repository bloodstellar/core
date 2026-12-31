// Asks a server random questions from a file, one after the other on each
// connection, and prints the answers per second, the median and the 99th
// percentile of the time for one in milliseconds, and how many were refused.
// usage: load PORT FILE CONNECTIONS SECONDS
package main

import (
	"bufio"
	"bytes"
	"fmt"
	"io"
	"log"
	"math/rand"
	"net"
	"net/http"
	"os"
	"slices"
	"strconv"
	"strings"
	"time"
)

type run struct {
	took    []time.Duration
	refused int
}

func must(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

func main() {
	if len(os.Args) != 5 {
		log.Fatal("usage: load PORT FILE CONNECTIONS SECONDS")
	}
	questions, err := os.ReadFile(os.Args[2])
	must(err)
	connections, err := strconv.Atoi(os.Args[3])
	must(err)
	seconds, err := strconv.ParseFloat(os.Args[4], 64)
	must(err)
	var requests [][]byte
	for line := range strings.Lines(string(questions)) {
		requests = append(requests, fmt.Appendf(nil,
			"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: %d\r\n\r\n%s", len(line), line))
	}

	start := time.Now()
	stop := start.Add(time.Duration(seconds * float64(time.Second)))
	runs := make(chan run)
	for seed := range connections {
		go func() { runs <- ask("127.0.0.1:"+os.Args[1], requests, int64(seed), stop) }()
	}
	var all run
	for range connections {
		one := <-runs
		all.took = append(all.took, one.took...)
		all.refused += one.refused
	}
	elapsed := time.Since(start).Seconds()
	slices.Sort(all.took)
	at := func(share float64) float64 {
		return all.took[int(share*float64(len(all.took)))].Seconds() * 1000
	}
	fmt.Printf("%.0f %.3f %.3f %d\n", float64(len(all.took))/elapsed, at(0.5), at(0.99), all.refused)
}

func ask(address string, requests [][]byte, seed int64, stop time.Time) run {
	link, err := net.Dial("tcp", address)
	must(err)
	defer link.Close()
	dice := rand.New(rand.NewSource(seed))
	reader := bufio.NewReaderSize(link, 1<<17)
	body := bytes.NewBuffer(make([]byte, 0, 1<<20))
	var done run
	for time.Now().Before(stop) {
		sent := time.Now()
		_, err := link.Write(requests[dice.Intn(len(requests))])
		must(err)
		answer, err := http.ReadResponse(reader, nil)
		must(err)
		body.Reset()
		_, err = io.Copy(body, answer.Body)
		must(err)
		done.took = append(done.took, time.Since(sent))
		if !bytes.Contains(body.Bytes()[:min(60, body.Len())], []byte(`"result"`)) {
			done.refused++
		}
	}
	return done
}
