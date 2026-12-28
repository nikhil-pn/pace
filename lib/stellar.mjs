// Small helpers around the Stellar SDK: accounts, contract calls and retries.
import {
  Asset,
  Keypair,
  Networks,
  Operation,
  TransactionBuilder,
  contract,
  hash,
  rpc,
} from "@stellar/stellar-sdk";

export const RPC_URL =
  globalThis.process?.env?.PACE_RPC_URL ?? "https://soroban-testnet.stellar.org";
const FRIENDBOT = "https://friendbot.stellar.org";
const PASSPHRASE = Networks.TESTNET;
const FEE = "100000"; // stroops, at most 0.01 test XLM per call
const TIMEOUT_SECONDS = 120;

export const server = new rpc.Server(RPC_URL);
export const explorer = (kind, id) =>
  `https://stellar.expert/explorer/testnet/${kind}/${id}`;

const toHex = (bytes) =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
export const sha256 = (bytes) => toHex(hash(bytes));

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const TRANSIENT =
  /timeout|timed out|ECONN|ENOTFOUND|EAI_AGAIN|socket|network error|fetch failed|429|50[234]|TRY_AGAIN|tx_?bad_?seq|tx_?too_?late|could not be found|Account not found|retry later|queue full/i;

/** Runs `action`, trying again when the network (not the contract) failed. */
export async function withRetry(action, attempts = 40) {
  for (let attempt = 1; ; attempt += 1) {
    try {
      return await action(attempt);
    } catch (error) {
      const text = `${error?.message ?? ""} ${error?.code ?? ""}`;
      if (attempt >= attempts || !TRANSIENT.test(text)) throw error;
      await pause(Math.min(1_500 * attempt, 10_000));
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

/**
 * Waits until a transaction has a result. One that is still unknown after its time
 * limit can never go through, so it is safe to send a new one.
 */
export async function finished(id) {
  const deadline = Date.now() + (TIMEOUT_SECONDS + 15) * 1_000;
  for (;;) {
    const found = await withRetry(() => server.getTransaction(id));
    if (found.status !== "NOT_FOUND") return found;
    if (Date.now() > deadline) throw new Error(`${id} timed out`);
    await pause(1_000);
  }
}

/** Sends plain operations. Contract operations need `simulate` for their fees. */
async function sendOperations(source, operations, { signers = [], simulate = false } = {}) {
  return withRetry(async () => {
    const account = await server.getAccount(source.publicKey());
    const builder = new TransactionBuilder(account, {
      fee: FEE,
      networkPassphrase: PASSPHRASE,
    }).setTimeout(TIMEOUT_SECONDS);
    operations.forEach((operation) => builder.addOperation(operation));
    let transaction = builder.build();
    if (simulate) transaction = await server.prepareTransaction(transaction);
    transaction.sign(source, ...signers);
    const sent = await server.sendTransaction(transaction);
    if (sent.status === "TRY_AGAIN_LATER") throw new Error("TRY_AGAIN_LATER");
    if (sent.status === "ERROR") {
      throw new Error(`rejected: ${JSON.stringify(sent.errorResult)}`);
    }
    const done = await finished(sent.hash);
    if (done.status !== "SUCCESS") throw new Error(`${sent.hash}: ${done.status}`);
    return sent.hash;
  });
}

/** The contract that wraps testnet lumens as a token. */
export const NATIVE_TOKEN = Asset.native().contractId(PASSPHRASE);
export const newKeypair = () => Keypair.random();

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
  sendOperations(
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
  await sendOperations(
    issuer,
    [
      ...holders.map((k) => Operation.changeTrust({ asset, source: k.publicKey() })),
      Operation.payment({
        destination: holders[0].publicKey(),
        asset,
        amount: supply,
      }),
    ],
    { signers: holders },
  );
  await sendOperations(issuer, [Operation.createStellarAssetContract({ asset })], {
    simulate: true,
  });
  return asset.contractId(PASSPHRASE);
}

export async function uploadWasm(keypair, wasm) {
  await sendOperations(keypair, [Operation.uploadContractWasm({ wasm })], {
    simulate: true,
  });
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
export function connect(contractId, wasm, keypair) {
  const spec = contract.Spec.fromWasm(wasm);
  // The SDK reports an error by its comment only, which can be empty.
  for (const error of spec.errorCases()) {
    error.doc = [error.name, error.doc].map(String).filter(Boolean).join(": ");
  }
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
    const simulated = unwrap(method, transaction.result);
    await transaction.sign();
    const id = toHex(transaction.signed.hash());
    try {
      const sent = await transaction.send();
      return { hash: id, result: unwrap(method, sent.result) };
    } catch (error) {
      // The answer can get lost although the transaction went through. Sending it
      // again would then be refused as a repeat, so look before retrying.
      const found = await withRetry(() => server.getTransaction(id));
      if (found.status === "SUCCESS") return { hash: id, result: simulated };
      throw error;
    }
  });
}

/** Reads from a contract by simulation. Needs no account and costs nothing. */
export const read = (client, method, args) =>
  withRetry(async () => unwrap(method, (await client[method](args)).result));

/** How much of a Stellar asset an address holds. */
export async function tokenBalance(token, id) {
  const client = await withRetry(() =>
    contract.Client.from({ ...options(), contractId: token }),
  );
  return read(client, "balance", { id });
}

/** The code a contract runs on the network right now. */
export const deployedWasmHash = async (contractId) =>
  sha256(await withRetry(() => server.getContractWasmByContractId(contractId)));
