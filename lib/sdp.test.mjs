import assert from "node:assert/strict";
import test from "node:test";

import { disbursementFile, toAmount } from "./sdp.mjs";

const payday = { perShare: 50_766_543_210n, paymentId: "pace-0-34" };
const make = (csv) => disbursementFile(csv, payday);

test("amounts are written exactly", () => {
  assert.equal(toAmount(36_000_000_000n), "3600");
  assert.equal(toAmount(50_766_543_210n), "5076.654321");
  assert.equal(toAmount(1n), "0.0000001");
  assert.equal(toAmount(100_000_000n), "10");
});

test("every person gets the amount times their shares", () => {
  const list =
    "phone,id,verification,shares\n+380445550001,A1,1999-03-30,1\n+380445550002,A2,1980-01-02,4\n";
  const file = make(list);
  assert.equal(
    file.csv,
    "phone,id,verification,amount,paymentID\n" +
      "+380445550001,A1,1999-03-30,5076.654321,pace-0-34\n" +
      "+380445550002,A2,1980-01-02,20306.617284,pace-0-34\n",
  );
  assert.deepEqual([file.people, file.shares, file.total], [2, 5, 253_832_716_050n]);
});

test("without a shares column everyone has one, and Windows files work", () => {
  const file = make("\uFEFFemail,id\r\na@example.org,1\r\nb@example.org,2\r\n");
  assert.equal(file.shares, 2);
  assert.match(file.csv, /^email,id,amount,paymentID\na@example.org,1,5076.654321,/);
});

test("a wrong list is refused and the line is named", () => {
  const refused = (csv, why) => assert.throws(() => make(csv), why);
  refused("id\n1\n", /phone or an email/);
  refused("phone,email,id\n+380445550001,a@b.co,1\n", /phone or an email/);
  refused("phone\n+380445550001\n", /id column/);
  refused("phone,id,amount\n+380445550001,1,9\n", /unknown column: amount/);
  refused("phone,id\n", /empty/);
  refused("phone,id\n0445550001,1\n", /line 2: not a valid phone/);
  refused(
    "phone,id\n+380445550001,1\n+380445550001,2\n",
    /line 3: the same phone is on line 2/,
  );
  refused("email,id\nA@b.co,1\na@b.co,2\n", /line 3: the same email/);
  refused("phone,id\n+380445550001,\n", /line 2: the id/);
  refused("phone,id\n+380445550001,1,2\n", /line 2 has 3 cells/);
  refused('phone,id\n+380445550001,"1"\n', /quotation/);
  refused("phone,id,shares\n+380445550001,1,0\n", /shares must be/);
  const many = Array.from({ length: 10_001 }, (_, i) => `a${i}@example.org,${i}`);
  refused(`email,id\n${many.join("\n")}`, /more than 10000/);
  assert.equal(make(`email,id\n${many.slice(1).join("\n")}`).people, 10_000);
  assert.throws(() => disbursementFile("email,id\na@b.co,1", { perShare: 0n }), /nothing/);
});
