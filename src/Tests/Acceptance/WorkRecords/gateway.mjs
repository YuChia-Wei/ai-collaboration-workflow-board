import { startReferenceBoard } from "../board.mjs";
import { verifyHandoff } from "../../Conformance/WorkRecords/gateway.mjs";
import { sqliteFaults } from "../../Conformance/Board/sqlite.mjs";

await verifyHandoff(startReferenceBoard, sqliteFaults("reference"));
