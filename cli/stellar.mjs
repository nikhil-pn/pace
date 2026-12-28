// Small helpers around the Stellar SDK: accounts, contract calls and retries.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

import {
  Asset,
  Keypair,
  Networks,
  Operation,
  TransactionBuilder,
  contract,
  rpc,
} from "@stellar/stellar-sdk";

export const RPC_URL = process.env.PACE_RPC_URL ?? "https://soroban-testnet.stellar.org";
const FRIENDBOT = "https://friendbot.stellar.org";
const PASSPHRASE = Networks.TESTNET;
const FEE = "100000"; // stroops, at most 0.01 test XLM per call
const TIMEOUT_SECONDS = 60;

export const server = new rpc.Server(RPC_URL);
export const explorer = (kind, id) =>
  `https://stellar.expert/explorer/testnet/${kind}/${id}`;

const wasmFile = (name) => new URL(`../wasm/${name}.wasm`, import.meta.url);
export const readWasm = (name) => readFileSync(wasmFile(name));
export const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const TRANSIENT =
  /timeout|timed out|ECONN|ENOTFOUND|EAI_AGAIN|socket|network error|fetch failed|429|50[234]|TRY_AGAIN|txBadSeq|txTooLate|could not be found/i;

/** Runs `action`, trying again when the network (not the contract) failed. */
export async function withRetry(action, attempts = 5) {
  for (let attempt = 1; ; attempt += 1) {
    try {
      return await action(attempt);
    } catch (error) {
      const text = `${error?.message ?? ""} ${error?.code ?? ""}`;
      if (attempt >= attempts || !TRANSIENT.test(text)) throw error;
      await pause(1_500 * attempt);
    }
  }
}

/** Runs `worker` over `items`, at most `limit` at a time, keeping the order. */
export async function mapLimit(items, limit, worker) {
  const results = new Array(items.length);
  let next = 0;
  const lane = async () => {
    while (next < items.length) {
      const i = next++;
      results[i] = await worker(items[i], i);
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, lane));
  return results;
}

async function sendClassic(source, operations, signers = []) {
  return withRetry(async () => {
    const account = await server.getAccount(source.publicKey());
    const builder = new TransactionBuilder(account, {
      fee: FEE,
      networkPassphrase: PASSPHRASE,
    }).setTimeout(TIMEOUT_SECONDS);
    operations.forEach((operation) => builder.addOperation(operation));
    let transaction = builder.build();
    if (operations[0].body().switch().name === "invokeHostFunction") {
      transaction = await server.prepareTransaction(transaction);
    }
    transaction.sign(source, ...signers);
    const sent = await server.sendTransaction(transaction);
    if (sent.status === "TRY_AGAIN_LATER") throw new Error("TRY_AGAIN_LATER");
    if (sent.status === "ERROR") {
      throw new Error(`rejected: ${sent.errorResult?.result().switch().name}`);
    }
    const done = await server.pollTransaction(sent.hash, { attempts: 40 });
    if (done.status !== "SUCCESS") throw new Error(`${sent.hash}: ${done.status}`);
    return { hash: sent.hash, value: done.returnValue };
  });
}

/** Asks Friendbot for one funded account; everything else is paid from it. */
export async function fundedAccount() {
  const keypair = Keypair.random();
  await withRetry(async () => {
    const reply = await fetch(`${FRIENDBOT}?addr=${keypair.publicKey()}`);
    if (!reply.ok) throw new Error(`Friendbot answered ${reply.status}: 503`);
  });
  await withRetry(() => server.getAccount(keypair.publicKey()));
  return keypair;
}

export const createAccounts = (from, keypairs, xlm) =>
  sendClassic(
    from,
    keypairs.map((k) =>
      Operation.createAccount({ destination: k.publicKey(), startingBalance: xlm }),
    ),
  );

/**
 * Issues a test currency, lets `holders` hold it, gives `supply` to the first
 * of them and returns the address of its Stellar asset contract.
 */
export async function issueToken(issuer, code, holders, supply) {
  const asset = new Asset(code, issuer.publicKey());
  await sendClassic(
    issuer,
    [
      ...holders.map((k) => Operation.changeTrust({ asset, source: k.publicKey() })),
      Operation.payment({
        destination: holders[0].publicKey(),
        asset,
        amount: supply,
      }),
    ],
    holders,
  );
  await sendClassic(issuer, [Operation.createStellarAssetContract({ asset })]);
  return asset.contractId(PASSPHRASE);
}

export async function uploadWasm(keypair, name) {
  const wasm = readWasm(name);
  await sendClassic(keypair, [Operation.uploadContractWasm({ wasm })]);
  return sha256(wasm);
}

const options = (keypair) => ({
  rpcUrl: RPC_URL,
  networkPassphrase: PASSPHRASE,
  fee: FEE,
  ...(keypair && {
    publicKey: keypair.publicKey(),
    ...contract.basicNodeSigner(keypair, PASSPHRASE),
  }),
});

export async function deploy(keypair, wasmHash, args) {
  const transaction = await withRetry(() =>
    contract.Client.deploy(args, { ...options(keypair), wasmHash }),
  );
  const sent = await transaction.signAndSend();
  return { id: sent.result.options.contractId, hash: sent.sendTransactionResponse.hash };
}

/** A client that signs with `keypair`, or a read-only one without it. */
export function connect(contractId, name, keypair) {
  const spec = contract.Spec.fromWasm(readWasm(name));
  return new contract.Client(spec, { ...options(keypair), contractId });
}

const unwrap = (method, result) => {
  if (result?.isErr?.()) {
    throw new Error(`${method} refused: ${result.unwrapErr().message}`);
  }
  return result?.isOk?.() ? result.unwrap() : result;
};

/** Sends one contract call and waits for it. Returns its hash and result. */
export function send(client, method, args) {
  return withRetry(async () => {
    const transaction = await client[method](args, {
      timeoutInSeconds: TIMEOUT_SECONDS,
    });
    unwrap(method, transaction.result);
    const sent = await transaction.signAndSend();
    return {
      hash: sent.sendTransactionResponse.hash,
      result: unwrap(method, sent.result),
    };
  });
}

/** Reads from a contract by simulation. Needs no account and costs nothing. */
export const read = (client, method, args) =>
  withRetry(async () => unwrap(method, (await client[method](args)).result));

/** The code a contract runs on the network right now. */
export const deployedWasmHash = async (contractId) =>
  sha256(await withRetry(() => server.getContractWasmByContractId(contractId)));
