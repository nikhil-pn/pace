// Makes the payout file for the Stellar Disbursement Platform in the browser. The
// list of people is never uploaded.
import { disbursementFile } from "../lib/sdp.mjs";
import { byId, element, money, monthName, tokens } from "./page.js";

const EXAMPLE = `phone,id,verification,shares
+380445550001,HH-001,1984-05-17,1
+380445550002,HH-002,1990-11-02,2
+380445550003,HH-003,1979-08-23,4`;

export function enableSend({ record }) {
  const form = byId("send-form");
  const { month, people } = form.elements;
  record.rounds.forEach((round, i) =>
    month.append(element("option", monthName(round.date), { value: i })),
  );
  month.value = record.rounds.length - 1;
  people.value = EXAMPLE;

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const result = byId("send-result");
    const payday = Number(month.value);
    try {
      const file = disbursementFile(people.value, {
        perShare: BigInt(record.rounds[payday].amount),
        paymentId: `pace-${record.stipend.programme}-${payday + 1}`,
      });
      const url = URL.createObjectURL(new Blob([file.csv], { type: "text/csv" }));
      const name = `pace-payday-${payday + 1}.csv`;
      const download = element("a", `Download ${name}`, { href: url, download: name });
      result.replaceChildren(
        `${file.people} rows, ${file.shares} shares, ` +
          `${money(tokens(file.total))} in total. `,
        download,
        element("pre", file.csv.split("\n").slice(0, 4).join("\n")),
      );
    } catch (error) {
      result.textContent = `Not made: ${error.message}.`;
    }
  });
}
