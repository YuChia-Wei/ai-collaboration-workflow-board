# Test Coding Standards (.NET)

Rule ID: `CONTRACT-SEMANTICS-001` applies when tests verify preconditions,
postconditions, or invariants.

This document defines coding standards for Domain, Use Case, Handler adapter, Controller, and integration tests.

---

The style, runner, test base-class and mocking constraints below apply within
the target's adopted .NET test profile and rule scope. Outside that scope,
use the target's runner, contracts and observable evidence requirements.

## 📌 Overview

Choose the form from the behavior being verified (section 3.1). Resolve the
BDDfy default (section 3.2) and mocking library (section 6) separately.
Neither tool choice changes which scenarios require Given-When-Then (GWT).

---

## 🏷️ Illustrative Pattern Markers

Use these text patterns as review hints within the adopted test profile. Check
whether any target-selected automation actually runs them and review its output
in scope. Confirm the configured runner and libraries, inspect the scenario steps
and assertions against the behavior contract, and use the selected runner's
results for execution evidence.

```yaml
# Test framework rules
Pattern (forbidden, i): NUnit|MSTest|\[TestClass\]|\[TestMethod\]
Pattern (optional, any): BDDfy|TestStack\.BDDfy|Gherkin-style

# Mock rules
Pattern (optional, any): Substitute\.For

# Prohibit BaseTestClass
Pattern (forbidden, ignore-comment): BaseTestClass|BaseUseCaseTest
```

---

## 🔴 Mandatory Rules (MUST FOLLOW)

### 1. Test Framework Selection

| Test Type | Framework | Description |
|---------|------|------|
| Unit test | xUnit | Apply section 3.1 even for a one-line calculation |
| Use Case and integration tests | xUnit | Apply the runner decision in section 3.2 |
| ASP.NET Core host tests | WebApplicationFactory | Exercise the actual HTTP boundary |
| Mocking | NSubstitute by default | Use the explicit target `testing.mocking` selection when present |
| Assertions | FluentAssertions | Recommended |

---

### 2. Do Not Use BaseTestClass

**Mandatory**: Test classes must be independent and must not inherit any test base class.

```csharp
// ❌ Incorrect: uses BaseTestClass
public class CreateProductUseCaseTests : BaseTestClass
{
    // FORBIDDEN!
}

// ❌ Incorrect: uses a shared base class
public class CreateProductUseCaseTests : IntegrationTestBase
{
    // FORBIDDEN!
}

// ✅ Correct: independent test class
public class CreateProductUseCaseTests
{
    private readonly IAggregateRepository<Product, ProductId> _repository;
    private readonly CreateProductUseCase _useCase;

    public CreateProductUseCaseTests()
    {
        _repository = Substitute.For<IAggregateRepository<Product, ProductId>>();
        _useCase = new CreateProductUseCase(_repository, ...);
    }
}
```

---

### 3.1. Given-When-Then semantics

Under `TEST-GWT-001`, start with the requirement, acceptance example or
contract. What decision would a wrong result change, and for whom?

- **Business behavior requires GWT.** For Specification by Example (SbE)
  and BDD, choose a concrete case that explains why the rule matters.
  Show the relevant party and circumstances, the action and the observable
  result in domain language. Keep the reason in the example or its source.
  This includes refusals, calculations and mixed business/technical cases,
  regardless of test level, method length or a "contract test" label.
- **A purely technical check may use Arrange-Act-Assert (3A)** when it
  verifies only a mechanism or mathematical property and no supplied
  scenario or target rule requires GWT. Inline setup, one operation and
  direct assertions can suffice for a compact technical contract. Keep
  independent expectations, source traceability and all required effects.
  A helper check cannot replace the business example it supports.
- Preserve existing scenario and step obligations. If intent is unclear,
  inspect the linked examples and callers before choosing. Surface a
  missing decision or reason instead of inventing one or assuming the
  technical exception.

#### Same numbers, different questions

In this example the warehouse must ship the entire order in the fewest
boxes, each holding at most six items. Seven items need two boxes. One
would leave an item behind and three would waste a box. Use the target's
actual rule, values and API. A single observed result cannot establish capacity.

```csharp
[Fact]
public void Should_reserve_two_boxes_when_seven_items_exceed_one_box()
{
    var shipment = GivenShipment(items: 7, capacityPerBox: 6);
    var boxes = WhenPlanningDispatch(shipment);
    ThenBoxesRequired(boxes, expected: 2);
}

private static Shipment GivenShipment(int items, int capacityPerBox) =>
    new Shipment(items, capacityPerBox);
private static int WhenPlanningDispatch(Shipment shipment) => shipment.BoxCount();
private static void ThenBoxesRequired(int actual, int expected) => Assert.Equal(expected, actual);
```

The generic helper must return the smallest integer greater than or equal
to the quotient. A technical 3A test can check it directly.

```csharp
[Fact]
public void Should_round_up_when_positive_division_has_a_remainder()
{
    const int dividend = 7, divisor = 6;
    var quotient = IntegerMath.DivideRoundingUp(dividend, divisor);
    Assert.Equal(2, quotient);
}
```

The helper can pass while dispatch uses the wrong capacity. Conversely,
`boxes >= 0` accepts both one and three even inside a named Then step.
Check scenario readability and the ability to detect a wrong answer separately.

#### Scenario expression

Create or maintain a `.feature` file when supplied by requirements, explicitly
requested or required by the target's Gherkin runner profile. Follow the
[Gherkin Feature Storage Guide](gherkin-feature-storage.md) in those cases.
Otherwise express the selected GWT scenario directly in C#.

#### Step Methods And Scenario Readability

For business and other GWT scenarios, the test method must read as
behavior-specific Given/When/Then step calls, directly or through the
selected fluent runner. Comments alone or generic `Setup`, `Execute` and
`Check` calls cannot express those steps. A plain xUnit choice retains them.

| Step | Responsibility | Must not substitute for |
| --- | --- | --- |
| Given | Establish the scenario's data/state and controlled dependency responses. Put reusable construction mechanics in helpers. | The primary action or the scenario's outcome assertions. Fixture guards may fail fast but are not Then coverage. |
| When | Execute the real subject's primary behavior once per scenario/data row and capture its result, state or exception. An intentional multi-operation behavior must be explicit in the design. | A mock of the subject, a fabricated result, or a hidden repeat of the action during verification. |
| Then / And | Assert each specified observable value, relation, state, event or exception against the result of that When. | Re-executing the subject, calculating the expected answer using its algorithm, or merely checking that no exception occurred when a value is specified. |

Keep material inputs and expected values visible in the scenario method or its
explicitly bound theory row. A business-named builder may encapsulate irrelevant
defaults; it must not hide the values that distinguish scenarios. Use fresh
per-test state, instance fixtures with isolated scenario state, or explicit
arguments/results. Avoid static mutable scenario fields and test-order coupling.
A result field must distinguish "not executed" from a legitimate default result
(for example, nullable captured data with a Then assertion that it is present).

For asynchronous behavior, await the step to completion using the selected
runner's supported Task API. Do not use `async void`, fire-and-forget actions,
`.Wait()` or `.Result`. Capture expected exceptions during When (for example
with xUnit `Record.ExceptionAsync`) and assert the required type and relevant
details during Then; do not swallow exceptions to make the test green. A bounded
eventual assertion may wait for an observable asynchronous outcome, but must not
repeat the command/query that caused it.

Use the [GWT handoff contract](../../engineering-common/references/GWT-TEST-HANDOFF-CONTRACT.md)
to preserve scenario/data-row IDs, source/AC bindings and every Then-to-assertion
mapping. Parameterized cases are valid when each row remains identifiable and
uses the same behavior and assertion responsibilities. A generated report,
method-name match, successful build or passing run alone cannot prove that the
scenario was implemented faithfully.

---

### 3.2. BDDfy default and explicit opt-out

`TEST-BDDFY-001` defaults to BDDfy for Use Case and integration scenarios
in the adopted profile. Use plain xUnit for those scenarios only when the
team explicitly opts out. Check the target's decision and test configuration.
Choosing 3A does not opt out of a runner requirement. Either runner retains
the applicable `TEST-GWT-001` steps. Inspect the actual assertions even
when the test calls `.BDDfy()`.

These alternative excerpts query a period without a budget. Supply the
real steps and fixture for the target.

#### Default BDDfy form

```csharp
[Fact]
public void Should_return_zero_when_query_month_has_no_budget()
{
    this.Given(x => x.GivenMonthlyBudget("202102", 28m))
        .When(x => x.WhenQueryingBudget(
            new DateOnly(2021, 1, 1), new DateOnly(2021, 1, 2)))
        .Then(x => x.ThenAmountShouldBe(0m))
        .BDDfy();
}
```

#### Plain xUnit after opt-out

```csharp
[Fact]
public async Task Should_return_zero_when_query_month_has_no_budget()
{
    GivenMonthlyBudget("202102", 28m);
    var actual = await WhenQueryingBudget(
        new DateOnly(2021, 1, 1), new DateOnly(2021, 1, 2));
    ThenAmountShouldBe(actual, 0m);
}
```

---

### 4. Test Data ID Rules

Use the target's ID type and allocation rules. Isolate independent tests
where their data can collide, including parallel runs and retries.

| Fixture | Example |
| --- | --- |
| Fresh in-memory state per test | Reuse a valid fixed value such as `new ProductId(17)` or `42L`. |
| Shared store | Isolate the tenant, schema or key space. For store-generated keys, use the returned ID. A fresh GUID string is one option for a compatible string key. |
| Duplicate-key or retry scenario | Reuse the same key deliberately within that scenario and isolate it from other tests. |

Apply the same reasoning to `userId` and `creatorId`. A fixture may reuse a
read-only reference, but a test creating that user must account for the
user's uniqueness boundary.

---

### 5. Contract Tests for DBC Validation

Cover each Aggregate precondition. Reach the intended state through supported
construction, transitions or restoration. Keep other inputs valid so the
test distinguishes the specified refusal from another guard firing.
Follow the [target's failure contract](../core/design-by-contract.md).

In this illustrative catalog, deletion freezes the listing. A later rename
must fail without changing the product or losing the pending deletion event.
This is a business scenario even in a contract test. Here the full state is
ID, name and lifecycle state, and pending events are immutable. Snapshot
child state and mutable event values too when the target has them.

```csharp
[Fact]
public void Should_reject_rename_when_product_is_deleted()
{
    var (product, pending) = GivenDeletedProduct(new ProductId(17), "Before");
    var error = WhenRenaming(product, "After");
    ThenRenameIsRefusedBecauseDeleted(error);
    ThenDeletionIsPreserved(product, new ProductId(17), "Before", pending);
}

private static (Product, IDomainEvent[]) GivenDeletedProduct(ProductId id, string name)
{
    var product = new Product(id, name);
    product.Delete();
    Assert.Equal((id, name, ProductState.Deleted), (product.Id, product.Name, product.State));
    var pending = product.PendingEvents.ToArray();
    Assert.Contains(pending, e => e is ProductDeleted deleted && id.Equals(deleted.ProductId));
    return (product, pending);
}

private static Exception? WhenRenaming(Product product, string name) =>
    Record.Exception(() => product.Rename(name));

private static void ThenRenameIsRefusedBecauseDeleted(Exception? error) =>
    Assert.IsType<ProductDeletedException>(error);

private static void ThenDeletionIsPreserved(
    Product product, ProductId id, string name, IDomainEvent[] pending)
{
    Assert.Equal((id, name, ProductState.Deleted), (product.Id, product.Name, product.State));
    Assert.Equal(pending, product.PendingEvents.ToArray());
}
```

For a result-based API, replace the two middle calls with
`var result = WhenRenaming(product, "After");` and
`ThenRenameIsRefusedBecauseDeleted(result);`. Replace their step bodies
and signatures as follows. Keep the Given and state/event checks. Use
the contract's error identity, independent of incidental message text.

```csharp
private static RenameResult WhenRenaming(Product product, string name) =>
    product.TryRename(name);

private static void ThenRenameIsRefusedBecauseDeleted(RenameResult result)
{
    Assert.False(result.IsSuccess);
    Assert.Equal(RenameError.ProductDeleted, result.Error);
}
```

---

### 6. Mocking Library Selection

NSubstitute is the `TEST-MOCK-001` profile default. Before generating or
reviewing mocks, resolve `testing.mocking` through the target-selected
`technologySelections` record and
[Target Technology Selection Policy](../../engineering-common/references/TECHNOLOGY-SELECTION-POLICY.md).

- When the target has adopted this profile and no explicit target selection
  exists, use NSubstitute.
- When an evidenced target selection exists, use that library consistently.
- Do not mix mocking libraries without an explicit migration decision.
- Changing the library does not change GWT, test independence, or boundary
  interaction rules.

```csharp
// ✅ Correct: NSubstitute
var repository = Substitute.For<IAggregateRepository<Product, ProductId>>();
repository.FindByIdAsync(Arg.Any<ProductId>(), Arg.Any<CancellationToken>())
    .Returns(Task.FromResult<Product?>(existingProduct));

// Verify the call
await repository.Received(1).SaveAsync(Arg.Any<Product>(), Arg.Any<CancellationToken>());

// Valid only when the target explicitly selects Moq
var repository = new Mock<IAggregateRepository<Product, ProductId>>();
repository.Setup(x => x.FindByIdAsync(...)).ReturnsAsync(existingProduct);
repository.Verify(x => x.SaveAsync(...), Times.Once);
```

---

### 7. Isolate Event Mapping and Test Initialization

When tests depend on global event mapping, bootstrap, or domain-event mapper registration:

- Use a single bootstrap initialization path
- Initialize defensively within each test
- Do not allow tests to overwrite one another's global mapping state

```csharp
public static class TestBootstrap
{
    [ModuleInitializer]
    public static void Init()
    {
        BootstrapConfig.Initialize();
    }
}
```

```csharp
public class OutboxIntegrationTests
{
    public OutboxIntegrationTests()
    {
        BootstrapConfig.Initialize();
    }
}
```

When event names use a mapping prefix:

- The prefix must be consistent
- Different tests must not overwrite the same mapper with different naming strategies

This rule primarily prevents:

- Global-state contamination
- Test-order dependencies
- Interference between parallel tests

---

## 🎯 Test Layering Strategy

### Test Pyramid

These proportions illustrate one test suite. Choose coverage by risk and
observable behavior. The percentages are not quotas.

```
         /\
        /E2E\      <- Fewest (5%)
       /------\
      /Integration\ <- Moderate (20%)
     /----------\
    / Controller \  <- More (25%)
   /--------------\
  /   Use Case    \ <- Many (25%)
 /------------------\
/    Unit Tests      \ <- Most (25%)
----------------------
```

### Responsibilities by Test Layer

| Layer | Scope | Framework | Mock Strategy |
|------|---------|---------|---------
| Unit Test | Domain logic, Value Objects | xUnit | No mocks |
| Use Case Test | Business flow | xUnit with the section 3.2 runner choice | Mock outbound ports |
| Handler Adapter Test | Input/failure mapping | xUnit | Mock one Use Case |
| Controller Test | HTTP behavior | WebApplicationFactory | Mock Use Case |
| Integration Test | Database, External API | xUnit | Real dependencies |
| E2E Test | Complete user journey | Playwright | No mocks |

Test the concrete Use Case directly for business-flow behavior. A Handler
adapter test verifies Command-to-Input mapping, exactly one Use Case call
and delivery-specific failure mapping. Keep repository interactions in the
Use Case test.

---

## 🎯 Test Naming Rules

### Naming Pattern

```csharp
// Pattern: Should_[expected_result]_when_[condition]

// ✅ Good names
Should_create_product_successfully_when_input_is_valid()
Should_throw_exception_when_name_is_null()
Should_return_404_when_product_not_found()

// ❌ Poor names
TestCreateProduct()  // Too vague
Test1()              // Meaningless
CreateProductTest()  // Does not describe the expected result
```

### GWT Step Naming

Use the language of the decision. For example, `WhenRenaming` and
`ThenRenameIsRefusedBecauseDeleted` (section 5) identify both the action
and the reason a generic `WhenExecuted` and `ThenFailed` would hide.

---

## 🎯 Test Data Construction

### Test Data Builder Pattern

Keep the lifecycle transition visible when it determines the outcome.
This builder supplies a fresh, active product for each call to `Build`.

```csharp
public class ProductBuilder
{
    private ProductId _id = new ProductId(17);
    private string _name = "Default Product";

    public static ProductBuilder AProduct() => new();

    public ProductBuilder WithId(ProductId id)
    {
        _id = id;
        return this;
    }

    public ProductBuilder WithName(string name)
    {
        _name = name;
        return this;
    }

    public Product Build() => new Product(_id, _name);
}
```

```csharp
var product = ProductBuilder.AProduct()
    .WithName("Custom Product")
    .Build();
product.Delete();
```

---

## 🔍 Checklist

Apply section 3.1 first. Business scenarios and selected GWT cases keep
their named steps. A technical 3A check still needs the real operation,
an independent expected outcome and applicable runner and isolation rules.

### Use Case Tests
- [ ] Preserves behavior-specific steps and assertions for scenarios
- [ ] Uses BDDfy by default; when the target team explicitly opts out, plain xUnit still retains Given / When / Then structure
- [ ] Uses the resolved `testing.mocking` selection; defaults to NSubstitute
- [ ] Does not mix mocking libraries without an explicit migration decision
- [ ] Does not inherit BaseTestClass
- [ ] Uses valid target IDs and isolates shared keys across cases, retries and parallel runs
- [ ] Follows the `Should_xxx_when_xxx` naming pattern
- [ ] Tests the concrete `*UseCase` directly and mocks outbound ports

### Handler Adapter Tests
- [ ] Mocks one Use Case interface
- [ ] Verifies only input mapping, a single invocation, and delivery failure mapping
- [ ] Does not replace the Use Case business-flow test with a Handler test

### Contract Tests
- [ ] Covers each precondition from a valid, verified starting state
- [ ] Checks the specified exception or failure result from the single action
- [ ] Checks that rejection preserves root and child state and the full pending-event sequence
- [ ] Seeds pending events where possible to detect clearing and verifies the specific event and subject when the scenario depends on them

### Controller Tests
- [ ] Uses WebApplicationFactory
- [ ] Mocks a Use Case interface rather than a Handler or Repository
- [ ] Verifies the HTTP status code
- [ ] Verifies the response body

### Integration / Mapping Tests
- [ ] Integration scenarios retain GWT and use the section 3.2 runner decision
- [ ] Test data follows the target's ID allocation and isolation rules
- [ ] Initializes global event mapping through a single bootstrap path
- [ ] Initializes defensively within the test
- [ ] Does not depend on mapper state left by a previous test

### Profile / Environment Tests
- [ ] The host, fixture, or test command selects the test profile
- [ ] Does not modify global environment variables inside the test class
- [ ] `TestInMemory` does not register EF Core / Npgsql
- [ ] `TestOutbox` has a complete persistence chain

---

## Scenario resources

### Finite State Transition Tables

For each command over a finite modeled lifecycle, maintain an explicit table of
every meaningful source state and its accepted, rejected or specified no-op
outcome. Include the resulting state, relevant child effects and required event
intent/count; refusal and no-op rows preserve all state and pending events.
Use valid fully loaded fixtures for each source state, so rejection is caused
by the transition rule rather than an unrelated missing field. Derive expected
rows from accepted business rules, not from the predicate under test.

For an illustrative `RequestPause` contract:

| Source state | Outcome | Result / observable effect |
| --- | --- | --- |
| Active | Accepted | PauseRequested; exactly one PauseRequested event |
| PauseRequested | No-op (only if accepted idempotency policy) | Same state/children/pending events |
| Paused | Rejected | Entire state/children/pending events unchanged |
| DeliveryDayChangeRequested | Rejected | Entire state/children/pending events unchanged |
| CancelRequested | Rejected | Entire state/children/pending events unchanged |
| Cancelled | Rejected | Entire state/children/pending events unchanged |
| Expired | Rejected | Entire state/children/pending events unchanged |
| Archived | Rejected | Entire state/children/pending events unchanged |

This example selects eight states; it does not prescribe a target lifecycle or
idempotency policy. Include any additional target state with its own sourced
expected outcome. Compare distinct
table keys with the supported enum/state set and reject duplicate/missing rows;
new states must require a decision. Multiple relevant input classes within one
state still need their own cases (invalid quantity or incomplete supplied prices,
for example). This table does not replace invariant, concurrency or selected
reconstruction evidence. Use the target's native test framework and runner.

Sample the application clock through its selected abstraction in application
tests. Pass fixed date/time values to domain tests; include relevant timezone,
effective-date and cutoff boundaries without giving the entity a clock.

- For an Aggregate or value object, use the accepted construction boundary and
  cover invariants, transition results and specified failures. Add event,
  serialization or replay cases only when the behavior is in scope.
- For an HTTP surface, use the actual route and verify response and error
  shapes as well as status. For a Reactor or outgoing message, await a bounded
  observation of the event the real operation produced. Use the selected
  adapter when its behavior is the claim.
- Keep state independent and expected values visible. Supply a controlled clock
  through the target's abstraction for relevant time behavior. Record scenario,
  data row and assertion mapping. Equivalent Then outcomes may share an
  assertion only where the handoff preserves traceability for each.
- Optional mutation or API/message contract testing addresses a selected
  evidence need. Required scenarios and adapter checks retain their own evidence.

- [BDD formulation and examples](../../engineering-common/bdd/README.md)
- [DDD, CA and conditional Inbox/Outbox test boundaries](../../engineering-common/bdd/architecture-boundaries.md)
- [.NET feature placement and runner selection](gherkin-feature-storage.md)
- [Selected transactional messaging contract](../integration/messaging/transactional-messaging-standards.md)

---

## Related Documents

- [aggregate-standards.md](../architecture/ddd-cqrs/aggregate-standards.md)
- [Design By Contract Semantics](../core/design-by-contract.md)
- [usecase-standards.md](../architecture/ddd-cqrs/usecase-standards.md)
- [controller-standards.md](../application-types/web-api/controller-standards.md)
- [Host configuration](../core/host-configuration.md)
- [Profile-based testing](profile-based-testing.md)
- [Persistence and messaging](../integration/messaging/persistence-and-messaging.md)
