# 2. Purpose and reference

## Defined

Create a database client with a terminal interface, written in Rust.

The main focus is to make queries easy through several consoles.
The JetBrains IDEs serve as reference for the use model.

Each console has a text editor. It is not just a command prompt.

The consoles work almost independently. They share the resources of the connection definition.

The independence includes the work in each editor and its results.
It does not guarantee session isolation when the consoles share a physical connection.

## Platforms

| Platform | Priority |
|---|---|
| macOS | Main target |
| Linux | Main target |
| Windows | Optional support |

## Privacy

**Defined:** collect no telemetry.
The application only touches the network to talk to the configured databases.

