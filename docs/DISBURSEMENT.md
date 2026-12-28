# Paying through the Stellar Disbursement Platform

The [Stellar Disbursement Platform](https://github.com/stellar/stellar-disbursement-platform-backend)
(SDP) is open-source software for sending money to many people by phone number or email. It
sends the amounts it is given. Pace decides what those amounts should be, and holds the money
for them.

## Set-up

1. Create a programme with one recipient: the SDP's distribution account, with one share for
   each person, up to 10,000 per account.
2. Keep the list of people in a file. It needs `phone` or `email` and `id`; `verification`,
   `walletAddress` and `shares` are optional. See
   [`programmes/people.example.csv`](../programmes/people.example.csv).

## Each payday

1. Anyone opens the payday and claims it. The money for everyone goes to the distribution
   account.
2. Make the upload file, on the page or with

   ```sh
   npm run sdp -- people.csv 12 CONTRACT:PROGRAMME > payday-12.csv
   ```

   It multiplies the amount on chain by each person's shares and puts the payday in
   `paymentID`. It warns if the shares in the file are not the shares the contract pays.
3. Upload the file to the SDP as a new disbursement.

The list of people is read on your own computer and never sent anywhere.

## What we checked

We ran the SDP's own parser and validator, `parseInstructionsFromCSV` at commit
[`a383b0b`](https://github.com/stellar/stellar-disbursement-platform-backend/tree/a383b0b09707feed3a971dce8218042ff32d9274)
(28 December 2026), on three files:

| File | Result |
| --- | --- |
| The example list, 3 households | Accepted |
| 10,000 people | Accepted |
| A wrong phone number and a negative amount | Refused, as it should be |

To repeat it, save the code below as `internal/serve/httphandler/pace_test.go` in a copy of
the SDP and run `PACE_FILE=/path/to/payday.csv go test ./internal/serve/httphandler -run Pace -v`.

```go
package httphandler

import (
	"context"
	"os"
	"testing"

	"github.com/stellar/stellar-disbursement-platform-backend/internal/data"
)

func TestPaceFile(t *testing.T) {
	file, err := os.Open(os.Getenv("PACE_FILE"))
	if err != nil {
		t.Fatal(err)
	}
	people, refused := parseInstructionsFromCSV(context.Background(), file,
		data.RegistrationContactTypePhone, data.VerificationTypeDateOfBirth)
	if refused != nil {
		t.Fatal(refused.Errors)
	}
	t.Logf("accepted: %d people", len(people))
}
```

We have not run a full SDP installation or sent a disbursement with it.
