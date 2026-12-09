# Contributing to Twigchat

Bug reports, ideas and pull requests are welcome. Small changes can be made right on GitHub.

## Report a bug or suggest something

[Open an issue](https://github.com/twigchat/twigchat/issues/new). For bugs, include your Twigchat version, whether Twitch or Kick is affected, and what happened. A screenshot helps if it shows the problem. Leave out private account details and conversations.

## Update the weeb filter

Changes to [data/weeb-filter.json](https://github.com/twigchat/twigchat/blob/develop/data/weeb-filter.json) are especially appreciated. Add missing terms, fix mistakes, or remove terms that catch unrelated messages. It's a never-ending cycle.

Keep each term in double quotes, separated by commas, and check for duplicates before adding more.

## Edit a file on GitHub

1. Open the file on the `develop` branch and click the pencil icon. If GitHub asks you to fork the repository, accept to create your own copy.
2. Make your changes, then click **Commit changes...** and write a short description.
3. Follow GitHub's prompts to propose the changes and open a pull request. Make sure its **base** branch is `develop`.
4. Briefly explain what you changed and click **Create pull request**.

GitHub runs the project checks automatically on your pull request. That's all you need for a small edit; there's nothing to install locally.
