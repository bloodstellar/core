// Serves ledger files with the handlers, the database and the defaults of the
// official RPC server, but without stellar-core.
// usage: official-rpc DIR DATABASE PORT
package main

import (
	"context"
	"fmt"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"time"

	"github.com/klauspost/compress/zstd"
	"github.com/sirupsen/logrus"

	supporthttp "github.com/stellar/go-stellar-sdk/support/http"
	supportlog "github.com/stellar/go-stellar-sdk/support/log"
	"github.com/stellar/go-stellar-sdk/xdr"

	"github.com/stellar/stellar-rpc/cmd/stellar-rpc/internal/host"
	"github.com/stellar/stellar-rpc/cmd/stellar-rpc/internal/jsonrpc"
	"github.com/stellar/stellar-rpc/cmd/stellar-rpc/internal/rpcv1"
	"github.com/stellar/stellar-rpc/cmd/stellar-rpc/internal/rpcv1/config"
	"github.com/stellar/stellar-rpc/cmd/stellar-rpc/internal/rpcv1/feewindow"
	"github.com/stellar/stellar-rpc/cmd/stellar-rpc/internal/rpcv1/sqlitedb"
)

var settings = map[string]string{
	"NETWORK_PASSPHRASE": "Public Global Stellar Network ; September 2015",
	// off by default, but the Blood server always has it, and it decides where a page ends
	"MAX_RESPONSE_BYTES": "67108864",
}

func must(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

func main() {
	if len(os.Args) != 4 {
		log.Fatal("usage: official-rpc DIR DATABASE PORT")
	}
	directory, database, port := os.Args[1], os.Args[2], os.Args[3]
	var cfg config.Config
	must(cfg.SetValues(func(key string) (string, bool) { value, ok := settings[key]; return value, ok }))
	logger := supportlog.New()
	logger.SetLevel(logrus.ErrorLevel)
	daemon := host.MakeNoOpDaemon()

	_, missing := os.Stat(database)
	db, err := sqlitedb.OpenSQLiteDB(database)
	must(err)
	if missing != nil {
		start := time.Now()
		writer := sqlitedb.NewReadWriter(logger, db, daemon, cfg.HistoryRetentionWindow, cfg.NetworkPassphrase)
		count := fill(writer, directory)
		fmt.Fprintf(os.Stderr, "wrote %d ledgers into the database in %.1f s\n", count, time.Since(start).Seconds())
	}

	mux := supporthttp.NewAPIMux(logger)
	mux.Handle("/", rpcv1.NewJSONRPCHandler(&cfg, rpcv1.HandlerParams{
		Daemon: daemon,
		FeeStatWindows: feewindow.NewFeeWindows(cfg.ClassicFeeStatsLedgerRetentionWindow,
			cfg.SorobanFeeStatsLedgerRetentionWindow, cfg.NetworkPassphrase, db),
		Logger:            logger,
		LedgerReader:      sqlitedb.NewLedgerReader(db),
		TransactionReader: sqlitedb.NewTransactionReader(logger, db, cfg.NetworkPassphrase),
		EventReader:       sqlitedb.NewEventReader(logger, db),
	}))
	server := &http.Server{
		Addr:         "127.0.0.1:" + port,
		Handler:      mux,
		ReadTimeout:  jsonrpc.DefaultHTTPReadTimeout,
		WriteTimeout: jsonrpc.WriteTimeout(cfg.MaxRequestExecutionDuration),
		IdleTimeout:  jsonrpc.DefaultHTTPIdleTimeout,
	}
	fmt.Fprintf(os.Stderr, "serving at http://127.0.0.1:%s\n", port)
	must(server.ListenAndServe())
}

func fill(writer sqlitedb.ReadWriter, directory string) int {
	files, err := filepath.Glob(filepath.Join(directory, "*.xdr.zst"))
	must(err)
	decoder, err := zstd.NewReader(nil)
	must(err)
	for _, path := range files {
		packed, err := os.ReadFile(path)
		must(err)
		raw, err := decoder.DecodeAll(packed, nil)
		must(err)
		var batch xdr.LedgerCloseMetaBatch
		must(batch.UnmarshalBinary(raw))
		ledger := batch.LedgerCloseMetas[0]
		tx, err := writer.NewTx(context.Background())
		must(err)
		must(tx.LedgerWriter().InsertLedger(ledger))
		must(tx.TransactionWriter().InsertTransactions(ledger))
		must(tx.EventWriter().InsertEvents(ledger))
		must(tx.Commit(ledger, nil))
	}
	return len(files)
}
