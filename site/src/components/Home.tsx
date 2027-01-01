import { Box, Button, Code, Container, Flex, Grid, Heading, Section, Table, Text } from "@radix-ui/themes";
import type { ReactNode } from "react";
import { Page, REPO } from "./Page";

/** Phones get a picture of a narrow window, because a wide one is too small to read there. */
function Shot({ name, alt, height, narrow, eager }: { name: string; alt: string; height: number; narrow: number; eager?: boolean }) {
  const phone = "(max-width: 600px)";
  const dark = "(prefers-color-scheme: dark)";
  return (
    <picture>
      <source srcSet={`/shots/${name}-phone-dark.png`} media={`${phone} and ${dark}`} width={380} height={narrow} />
      <source srcSet={`/shots/${name}-phone-light.png`} media={phone} width={380} height={narrow} />
      <source srcSet={`/shots/${name}-dark.png`} media={dark} />
      <img className="shot" src={`/shots/${name}-light.png`} alt={alt} width={1000} height={height} loading={eager ? "eager" : "lazy"} />
    </picture>
  );
}

const Terminal = ({ children }: { children: ReactNode }) => <pre className="terminal"><code>{children}</code></pre>;

const List = ({ title, items }: { title: string; items: string[] }) => (
  <Box>
    <Heading as="h3" size="4" mb="3">{title}</Heading>
    <ul className="plain">
      {items.map((item) => <li key={item}><Text color="gray">{item}</Text></li>)}
    </ul>
  </Box>
);

const SPEED = [
  ["Open a file", "90 ms"],
  ["Open a 10 MB file", "148 ms"],
  ["Open a folder with 50,000 files", "73 ms"],
  ["Search the text of 50,000 files", "531 ms"],
  ["Open a file when the app is not running", "481 ms"],
];

export function Home() {
  return (
    <Page>
      <Container size="3" px="4">
        <Section size="2" pb="6">
          <Heading size={{ initial: "8", sm: "9" }} mb="4">Just the code, please.</Heading>
          <Text as="p" size={{ initial: "4", sm: "5" }} color="gray" className="lead">
            Agents write most of it now, so you rarely need an IDE. You still need to read a file, check a change
            or fix a value. Plainview is a small, fast app for exactly that.
          </Text>
          <Flex gap="3" mt="5" wrap="wrap">
            <Button size="3" asChild><a href="/docs/getting-started/">Get started</a></Button>
            <Button size="3" variant="outline" color="gray" highContrast asChild><a href={REPO}>View on GitHub</a></Button>
          </Flex>
          <Text as="p" size="2" color="gray" mt="4">For macOS so far. No downloads yet, so you build it yourself.</Text>
        </Section>
        <Shot eager name="code" height={400} narrow={440} alt="Plainview with a file tree on the left and a TypeScript file on the right" />

        <Section size="3">
          <Heading as="h2" size="7" mb="3">Your agent can hand you a file</Heading>
          <Text as="p" size="4" color="gray" mb="5" className="lead">
            When it needs a secret or a second opinion, it runs one command. You get a window, and the agent waits.
          </Text>
          <Terminal>plainview .env --wait --focus STRIPE_KEY --message "Paste your Stripe test key"</Terminal>
          <Box my="5"><Shot name="env" height={300} narrow={380} alt="A .env file with the request on top, the Stripe key ready to edit, and every other value hidden" /></Box>
          <Text as="p" size="4" color="gray" mb="5" className="lead">
            Save, and it learns which keys changed. The values never pass through the chat.
          </Text>
          <Terminal>{'{"version":1,"id":"3f9a1c07","status":"saved","changed":["STRIPE_KEY"]}'}</Terminal>
          <Text as="p" mt="4"><a className="more" href="/docs/agents/">Let an agent ask you</a></Text>
        </Section>

        <Section size="2">
          <Heading as="h2" size="7" mb="3">See what changed</Heading>
          <Text as="p" size="4" color="gray" mb="5" className="lead">
            List the files that differ from the last commit, and read the changes where they happened. Files reload by
            themselves while an agent is working.
          </Text>
          <Shot name="diff" height={400} narrow={420} alt="A list of changed files, and a file with its removed and added lines marked" />
        </Section>

        <Section size="3">
          <Heading as="h2" size="7" mb="5">Small on purpose</Heading>
          <Grid columns={{ initial: "1", sm: "2" }} gap="6">
            <List title="It has" items={["A file tree, file finder and search", "Highlighting and rendered Markdown", "Small edits, saved only when you say so", "Your system's theme, and nothing to configure"]} />
            <List title="It will never have" items={["Autocomplete, linting or formatting", "A terminal or language servers", "Built-in AI, accounts or telemetry", "Plugins"]} />
          </Grid>
        </Section>

        <Section size="2">
          <Heading as="h2" size="7" mb="4">Quick enough to forget about</Heading>
          <Table.Root variant="surface">
            <Table.Body>
              {SPEED.map(([what, time]) => (
                <Table.Row key={what}>
                  <Table.RowHeaderCell>{what}</Table.RowHeaderCell>
                  <Table.Cell justify="end"><Text weight="bold">{time}</Text></Table.Cell>
                </Table.Row>
              ))}
            </Table.Body>
          </Table.Root>
          <Text as="p" size="2" color="gray" mt="3">
            From running the command until the window has drawn, or from typing until results show for search. Median of 3
            to 7 runs on an Apple M1 Pro with a test build. Measure your own with <Code>pnpm speed</Code>.
          </Text>
        </Section>
      </Container>
    </Page>
  );
}
