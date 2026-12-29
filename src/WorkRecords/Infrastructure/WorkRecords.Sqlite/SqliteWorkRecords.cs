using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using SqliteSupport;
using WorkRecords.Applications;
using WorkRecords.Domains;
using static WorkRecords.Domains.RecordJson;

namespace WorkRecords.Sqlite;

public sealed partial class SqliteWorkRecords : SqliteRepository, IWorkRecords
{
    private readonly string _humanSource;

    public SqliteWorkRecords(BoardDatabase database) : this(database, "local gateway owner") { }

    public static SqliteWorkRecords ForDesktop(BoardDatabase database) => new(database, "local desktop owner");

    private SqliteWorkRecords(BoardDatabase database, string humanSource) : base(database) => _humanSource = humanSource;

    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var command = db.CreateCommand();
        command.CommandText = """
            CREATE TABLE IF NOT EXISTS record_stores (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                PRIMARY KEY(product,profile,namespace));
            CREATE TABLE IF NOT EXISTS record_workflows (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                id TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY(product,profile,namespace,id));
            CREATE TABLE IF NOT EXISTS record_operations (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                id TEXT NOT NULL, principal TEXT NOT NULL, digest TEXT NOT NULL, receipt TEXT NOT NULL,
                PRIMARY KEY(product,profile,namespace,id));
            CREATE TABLE IF NOT EXISTS record_documents (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                workflow TEXT NOT NULL, document TEXT NOT NULL, revision INTEGER NOT NULL, content TEXT NOT NULL,
                PRIMARY KEY(product,profile,namespace,workflow,document,revision));
            CREATE TABLE IF NOT EXISTS record_events (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                seq INTEGER NOT NULL, workflow TEXT NOT NULL, body TEXT NOT NULL,
                PRIMARY KEY(product,profile,namespace,seq));
            CREATE INDEX IF NOT EXISTS record_workflow_events ON record_events(product,profile,namespace,workflow,seq);
            CREATE TABLE IF NOT EXISTS record_blobs (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                hash TEXT NOT NULL, content BLOB NOT NULL, PRIMARY KEY(product,profile,namespace,hash));
            CREATE TABLE IF NOT EXISTS record_roles (
                product TEXT NOT NULL, profile TEXT NOT NULL, namespace TEXT NOT NULL,
                principal TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY(product,profile,namespace,principal,role));
            """;
        command.ExecuteNonQuery();
    }

    private const string ScopeFilter = "product=$p AND profile=$k AND namespace=$n";
    private static SqliteCommand Command(SqliteTransaction tx, RecordScope scope, string sql, params (string,object)[] values)
    {
        var command = tx.Connection!.CreateCommand();
        command.Transaction = tx;
        command.CommandText = sql.Replace("@scope", ScopeFilter, StringComparison.Ordinal);
        command.Parameters.AddWithValue("$p",scope.ProductId.ToString());
        command.Parameters.AddWithValue("$k",scope.Profile);
        command.Parameters.AddWithValue("$n",scope.Human ? scope.Owner : scope.Namespace);
        foreach (var (key,value) in values) command.Parameters.AddWithValue("$"+key,value);
        return command;
    }

    private static int Write(SqliteTransaction tx, RecordScope scope, string sql, params (string,object)[] values)
    {
        using var command = Command(tx,scope,sql,values);
        return command.ExecuteNonQuery();
    }

    private static object? Value(SqliteTransaction tx, RecordScope scope, string sql, params (string,object)[] values)
    {
        using var command = Command(tx,scope,sql,values);
        return command.ExecuteScalar();
    }

    private static bool Exists(SqliteTransaction tx, RecordScope scope, string sql, params (string,object)[] values)
    {
        using var command = Command(tx, scope, sql, values);
        using var reader = command.ExecuteReader();
        return reader.Read();
    }

    private static long NextEventSequence(SqliteTransaction tx, RecordScope scope)
    {
        using var command = Command(tx, scope, "SELECT coalesce(max(seq),0) FROM record_events WHERE @scope");
        using var reader = command.ExecuteReader();
        if (!reader.Read()) throw new InvalidDataException("record_sequence_unavailable");
        return checked(reader.GetInt64(0) + 1);
    }

    private static JsonArray Rows(SqliteTransaction tx, RecordScope scope, string sql, params (string,object)[] values)
    {
        using var cmd = Command(tx,scope,sql,values);
        using var reader = cmd.ExecuteReader();
        var result = new JsonArray();
        while (reader.Read()) result.Add(JsonNode.Parse(reader.GetString(0)));
        return result;
    }

    private T Use<T>(RecordScope scope, bool write, Func<SqliteTransaction,T> run)
    {
        using var db = Open();
        using var tx = db.BeginTransaction(deferred: !write);
        Require(Exists(tx,scope,"SELECT 1 FROM products WHERE id=$p"), "product_not_found",404);
        var result = run(tx);
        tx.Commit();
        return result;
    }

    private static JsonObject? ReadObject(SqliteTransaction tx, RecordScope scope, string sql, string id)
        => Value(tx,scope,sql,("id",id)) is string body ? JsonNode.Parse(body)!.AsObject() : null;

    private const string ReadWorkflow = "SELECT body FROM record_workflows WHERE @scope AND id=$id";
    private const string ReadReceipt = "SELECT receipt FROM record_operations WHERE @scope AND id=$id";
    public JsonObject? Get(RecordScope scope, string workflow) => Use(scope,false,t => ReadObject(t,scope,ReadWorkflow,workflow));
    public JsonObject? Document(RecordScope scope,string workflow,string document,int revision) => Use(scope,false,t =>
    {
        var w=ReadObject(t,scope,ReadWorkflow,workflow);
        var versions=w?.Obj("documents")[document]?["revisions"] as JsonArray;
        if (revision<1 || versions is null || revision>versions.Count) return null;
        var selected=versions[revision-1]!.AsObject();
        if (scope.Human && !selected.ContainsKey("content"))
        {
            var text=Value(t,scope,"SELECT content FROM record_documents WHERE @scope AND workflow=$w AND document=$d AND revision=$r",
                ("w",workflow),("d",document),("r",revision));
            if (text is not string content) throw new WorkRecordFault(500,"document_content_missing");
            selected["content"]=content;
        }
        return selected;
    });
    public JsonObject? Receipt(RecordScope scope, string operation) => Use(scope,false,t => ReadObject(t,scope,ReadReceipt,operation));
    public JsonArray List(RecordScope scope) => Use(scope,false,t => Rows(t,scope,"SELECT body FROM record_workflows WHERE @scope ORDER BY id"));
    public JsonArray Events(RecordScope scope,long after) => Use(scope,false,t => Rows(t,scope,
        "SELECT body FROM record_events WHERE @scope AND seq>$after ORDER BY seq", ("after",after)));
    public byte[]? Blob(RecordScope scope,string hash) => Use(scope,false,t => Value(t,scope,
        "SELECT content FROM record_blobs WHERE @scope AND hash=$hash",("hash",hash)) as byte[]);

    public JsonObject Execute(RecordScope scope, JsonObject command, string principal, IReadOnlyList<string> roles)
    {
        var type = command.Text("type");
        Require(roles.Contains(type == "approve" ? "approve" : "write"), "forbidden", 403);
        Require(scope.Human || command.Text("namespace") == scope.Namespace, "forbidden", 403);
        var wid = command.Text("workflow_id");
        var oid = command.Text("operation_id");
        var digest = Hash(command);
        return Use(scope,true,tx =>
        {
            var old = ReadObject(tx,scope,ReadReceipt,oid);
            if (old is not null)
            {
                Require(old.Text("principal") == principal && old.Text("payload_hash") == digest,"idempotency_payload_mismatch",409);
                return old;
            }
            if (!scope.Human && type == "create_workflow")
                Require(!Exists(tx,scope,"SELECT 1 FROM record_workflows WHERE product=$p AND profile=$k AND id=$id",("id",wid)),
                    "already_exists",409);
            var before = ReadObject(tx,scope,ReadWorkflow,wid);
            var authored = type == "approve" && Exists(tx,scope,"""
                SELECT 1 FROM record_events WHERE @scope AND workflow=$id AND
                json_extract(body,'$.principal')=$actor AND json_extract(body,'$.command.type')='document'
                """,("id",wid),("actor",principal));
            var at = DateTime.UtcNow.ToString("O");
            var blobs = new Dictionary<string,byte[]>();
            var next = WorkRecord.Apply(scope.Human,before,command,principal,at,authored,blobs);
            var seq = NextEventSequence(tx, scope);
            var evt = new JsonObject { ["workflow_id"]=wid, ["namespace"]=scope.Namespace, ["operation_id"]=oid, ["principal"]=principal,
                ["client"]=command.OptionalText("client") ?? "unknown", ["session"]=command.OptionalText("session") ?? "unknown",
                ["identity_source"]=scope.Human ? _humanSource : "local synthetic bearer binding; client/session self-declared",
                ["before_revision"]=next.Version-1, ["after_revision"]=next.Version, ["at"]=at, ["command"]=command.DeepClone(), ["seq"]=seq };
            var receipt = PortableRecords.Receipt(oid,wid,principal,digest,seq,next.Version);
            if (scope.Human)
            {
                receipt.Remove("event_seq");
                receipt["service_contract_version"]="framework-board/1";
            }
            Write(tx,scope,"INSERT OR IGNORE INTO record_stores VALUES($p,$k,$n)");
            var snapshot=next.Snapshot();
            if (scope.Human)
                foreach (var (id,doc) in snapshot.Obj("documents"))
                    foreach (var entry in doc!.AsObject().Arr("revisions"))
                    {
                        var version=entry!.AsObject();
                        if (version.Remove("content",out var content))
                            Write(tx,scope,"INSERT INTO record_documents VALUES($p,$k,$n,$w,$d,$r,$text)",
                                ("w",wid),("d",id),("r",version.Int("revision")),("text",(string)content!));
                    }
            var statement = before is null ? "INSERT INTO record_workflows VALUES($p,$k,$n,$id,$body)" :
                "UPDATE record_workflows SET body=$body WHERE @scope AND id=$id AND json_extract(body,'$.revision')=$before";
            var affected = Write(tx,scope,statement,("id",wid),("body",snapshot.ToJsonString()),("before",next.Version-1));
            Require(affected==1,"revision_conflict",409);
            InsertEvent(tx,scope,evt);
            InsertReceipt(tx,scope,oid,principal,digest,receipt.ToJsonString());
            foreach (var (hash,bytes) in blobs) InsertBlob(tx,scope,hash,bytes);
            foreach (var role in roles) InsertRole(tx,scope,principal,role);
            return receipt;
        });
    }

    private static void InsertRole(SqliteTransaction tx, RecordScope scope,string principal,string role) =>
        Write(tx,scope,"INSERT OR IGNORE INTO record_roles VALUES($p,$k,$n,$actor,$role)",("actor",principal),("role",role));
    private static void InsertBlob(SqliteTransaction tx, RecordScope scope,string hash,byte[] bytes) =>
        Write(tx,scope,"INSERT OR IGNORE INTO record_blobs VALUES($p,$k,$n,$hash,$bytes)",("hash",hash),("bytes",bytes));
    private static void InsertEvent(SqliteTransaction tx, RecordScope scope,JsonObject e) =>
        Write(tx,scope,"INSERT INTO record_events VALUES($p,$k,$n,$seq,$id,$body)",
            ("seq",(long)e["seq"]!),("id",e.Text("workflow_id")),("body",e.ToJsonString()));
    private static void InsertReceipt(SqliteTransaction tx, RecordScope scope,string id,string actor,string hash,string receipt) =>
        Write(tx,scope,"INSERT INTO record_operations VALUES($p,$k,$n,$id,$actor,$hash,$receipt)",
            ("id",id),("actor",actor),("hash",hash),("receipt",receipt));

    public JsonObject Context(RecordScope scope,string workflow) => Use(scope,false,t =>
    {
        var w = ReadObject(t,scope,ReadWorkflow,workflow) ?? throw new WorkRecordFault(404,"not_found");
        var docs = w.Obj("documents");
        var index = new JsonArray();
        foreach (var (_,node) in docs)
        {
            var doc = node!.AsObject();
            var revisions = new JsonArray();
            foreach (var r in doc.Arr("revisions"))
                revisions.Add(new JsonObject { ["revision"]=r!["revision"]!.DeepClone(), ["hash"]=r["hash"]!.DeepClone() });
            index.Add(new JsonObject { ["id"]=doc.Text("id"), ["name"]=doc.Text("name"), ["deleted"]=doc["deleted"]!.DeepClone(),
                ["required"]=doc["required"]!.DeepClone(), ["revisions"]=revisions });
        }
        var missing = new JsonArray();
        foreach (var id in w.Strings("required_documents")) if (docs[id] is null || (bool?)docs[id]!["deleted"] == true) missing.Add(id);
        return new JsonObject { ["workflow"]=w, ["events"]=Rows(t,scope,"SELECT body FROM record_events WHERE @scope AND workflow=$id ORDER BY seq",("id",workflow)),
            ["document_index"]=index, ["complete"]=true, ["missing_required_documents"]=missing,
            ["pending_outbox"]="client-local: inspect CLI outbox before handoff", ["source_check_required"]=true, ["external_observations_are_current"]=false };
    });
}
