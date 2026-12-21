//Maya ASCII 2025 scene
requires maya "2025";
currentUnit -l centimeter -a degree -t film;
createNode transform -n "locator1";
	rename -uid "11111111-1111-1111-1111-111111111111";
	setAttr ".t" -type "double3" 0 5 0;
createNode locator -n "locatorShape1" -p "locator1";
	rename -uid "22222222-2222-2222-2222-222222222222";
	setAttr -k off ".v";
// End of simple_locator.ma
