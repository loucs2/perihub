#!/usr/bin/env bash
# アプリに入っている、ほかの人が作った部品のライセンスを1つのファイルにまとめる。
#
# 使い方：tools/licenses.sh > docs/licenses.txt
#   部品を増やしたり、版を変えたりしたら作り直して、ZIPに入れる。
set -euo pipefail
cd "$(dirname "$0")/.."
registry=$(cygpath -m "$(ls -d ~/.cargo/registry/src/*/ | head -1)")
cargo tree --locked --target x86_64-pc-windows-msvc --prefix none -e normal -f '{p}|{l}' \
    | sed 's/ (\*)//; s/ (proc-macro)//' | sort -u \
    | perl -e '
use strict; my $registry = shift; my (%users, @plain, $apache);
sub text { local $/; open my $h, "<", $_[0] or die $_[0]; my $t = <$h>; $t =~ s/\r//g; $t =~ s/\s+\z//; $t }
while (<STDIN>) {
    chomp; my ($name, $license) = split /\|/; $name =~ s/ v/ /; $name =~ s/ \(.*//;
    next if $name =~ /^perihub /;
    (my $folder = "$registry/$name") =~ s/ ([^ ]+)$/-$1/;
    opendir my $d, $folder or die "$folder"; my @all = sort readdir $d;
    my @files = map { "$folder/$_" } grep { /^(licen[cs]e|copying|unlicense|notice)/i && -f "$folder/$_" } @all;
    # どれかを選べる部品は、作者の名前が入っているMITを使う
    if ($license !~ /AND/ and my @mit = grep { /mit/i } @files) { @files = @mit }
    push @files, glob("\"$folder/fonts\"/*.txt") if $license =~ /OFL/;
    if (!grep { !/fonts/ } @files) {
        push @plain, "$name ($license)";
        die "本文がない部品：$name $license" unless $license =~ /Apache-2.0|BSL-1.0/;
    }
    for (@files) { my $t = text($_); push @{$users{$t}}, $name; $apache = $t if !$apache and /apache/i and $t =~ /END OF TERMS/ }
}
if (!$apache) { for my $f (glob("\"$registry\"/*/LICENSE-APACHE")) { my $t = text($f); if ($t =~ /END OF TERMS/) { $apache = $t; last } } }
my $line = "=" x 70;
print "このアプリに入っている、ほかの人が作った部品と、そのライセンス\n\n";
print "Third-party software included in this application\n\n";
print "次の部品は、Apache License 2.0（本文は最初の区切りの中）で使っています。\nclipboard-winとerror-codeは、Boost Software License 1.0です。\n\n";
print "  $_\n" for "Rust standard library (MIT OR Apache-2.0)", @plain;
print "\n$line\nApache License 2.0\n$line\n\n$apache\n";
delete $users{$apache};
for my $t (sort { $users{$a}[0] cmp $users{$b}[0] } keys %users) {
    my %seen; my @names = grep { !$seen{$_}++ } @{$users{$t}};
    print "\n$line\n", join("\n", @names), "\n$line\n\n$t\n";
}
' "$registry"
